use std::{
    collections::{BTreeSet, HashMap},
    fmt,
    sync::Arc,
    time::{Duration, Instant},
};

use jsonwebtoken::{
    AlgorithmFamily, DecodingKey, Header, Validation,
    dangerous::insecure_decode,
    decode, decode_header,
    jwk::{Jwk, KeyAlgorithm},
};
use reqwest::{Client, RequestBuilder, Response, Url, redirect::Policy};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use tokio::sync::{Mutex, MutexGuard, RwLock};

use crate::{
    person_name::PersonName,
    picture::{NotAPicture, Picture},
};

const CLOCK_SKEW_SECONDS: u64 = 30;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const PROFILE: &str = "profile";
const ACCESS_TOKEN_TYPES: [&str; 2] = ["at+jwt", "application/at+jwt"];

#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "IssuerSettings")]
pub struct TrustedIssuer {
    issuer: String,
    audiences: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IssuerSettings {
    issuer: String,
    audiences: Vec<String>,
}

#[derive(Debug)]
pub enum InvalidSignIn {
    NotAUrl,
    NotHttps,
    NoAudience,
    NotTheMcpPath,
    SharedAudience,
    HttpClient(reqwest::Error),
}

#[derive(Debug, Clone)]
pub struct McpUrl(Url);

pub struct SignIn {
    pub(crate) web: Authenticator,
    pub(crate) mcp: Authenticator,
    pub(crate) mcp_url: McpUrl,
}

#[derive(Debug, Clone, Copy)]
pub struct KeyRefresh {
    pub retry_after: Duration,
    pub keep_for: Duration,
}

#[derive(Clone)]
pub struct Authenticator {
    http: Client,
    refresh: KeyRefresh,
    issuers: Arc<Vec<Issuer>>,
    asked_about: Arc<Mutex<HashMap<Question, Instant>>>,
}

#[derive(PartialEq, Eq, Hash)]
struct Question {
    issuer: String,
    external_id: String,
    with_picture: bool,
}

pub struct Profile {
    pub name: Option<PersonName>,
    pub picture: PictureNews,
}

pub enum PictureNews {
    NotForThisApp,
    None,
    At(Url),
}

struct Issuer {
    trusted: TrustedIssuer,
    keys: RwLock<Keys>,
    last_attempt: Mutex<Option<Instant>>,
}

#[derive(Default)]
struct Keys {
    known: Vec<Jwk>,
    refreshed: Option<Instant>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub issuer: String,
    pub kind: UserKind,
    pub external_id: String,
    pub email: Option<String>,
    scopes: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserKind {
    Person,
    Script,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthError {
    InvalidToken,
    SignInUnavailable,
}

#[derive(Deserialize)]
struct IssuerClaim {
    iss: String,
}

#[derive(Deserialize)]
struct Claims {
    sub: Option<String>,
    client_id: Option<String>,
    #[serde(default)]
    scope: String,
    email: Option<String>,
    #[serde(default)]
    email_verified: bool,
}

#[derive(Deserialize)]
struct Discovery {
    issuer: String,
    jwks_uri: String,
    userinfo_endpoint: Option<String>,
}

#[derive(Deserialize)]
struct Userinfo {
    sub: String,
    name: Option<String>,
    picture: Option<String>,
}

#[derive(Deserialize)]
struct PublishedKeys {
    keys: Vec<Value>,
}

impl TrustedIssuer {
    pub fn new(
        issuer: &str,
        audiences: impl IntoIterator<Item = impl Into<String>>,
    ) -> Result<Self, InvalidSignIn> {
        let url = Url::parse(issuer).map_err(|_| InvalidSignIn::NotAUrl)?;
        if !is_private_to_us(&url) {
            return Err(InvalidSignIn::NotHttps);
        }
        let audiences: Vec<String> = audiences.into_iter().map(Into::into).collect();
        if audiences.is_empty() {
            return Err(InvalidSignIn::NoAudience);
        }
        Ok(Self {
            issuer: issuer.to_owned(),
            audiences,
        })
    }
}

pub(crate) fn is_private_to_us(url: &Url) -> bool {
    let is_this_computer = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    url.scheme() == "https" || (url.scheme() == "http" && is_this_computer)
}

impl McpUrl {
    pub(crate) const PATH: &str = "/mcp";
    pub(crate) const METADATA_PATH: &str = "/.well-known/oauth-protected-resource/mcp";

    pub fn new(url: &str) -> Result<Self, InvalidSignIn> {
        let parsed = Url::parse(url).map_err(|_| InvalidSignIn::NotAUrl)?;
        if !is_private_to_us(&parsed) {
            return Err(InvalidSignIn::NotHttps);
        }
        let is_exact = parsed.as_str() == url && url.ends_with(Self::PATH);
        if !is_exact || parsed.path() != Self::PATH {
            return Err(InvalidSignIn::NotTheMcpPath);
        }
        Ok(Self(parsed))
    }

    pub(crate) fn metadata(&self) -> Url {
        let mut url = self.0.clone();
        url.set_path(Self::METADATA_PATH);
        url
    }

    pub(crate) fn authority(&self) -> String {
        self.0.authority().to_owned()
    }
}

impl fmt::Display for McpUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl SignIn {
    pub fn new(
        trusted: Vec<TrustedIssuer>,
        mcp_url: McpUrl,
        refresh: KeyRefresh,
    ) -> Result<Self, InvalidSignIn> {
        let audience = mcp_url.to_string();
        if trusted
            .iter()
            .any(|trusted| trusted.audiences.contains(&audience))
        {
            return Err(InvalidSignIn::SharedAudience);
        }
        let for_mcp = trusted
            .iter()
            .map(|trusted| TrustedIssuer {
                issuer: trusted.issuer.clone(),
                audiences: vec![audience.clone()],
            })
            .collect();
        let client =
            |trusted| Authenticator::new(trusted, refresh).map_err(InvalidSignIn::HttpClient);
        Ok(Self {
            web: client(trusted)?,
            mcp: client(for_mcp)?,
            mcp_url,
        })
    }
}

impl Default for KeyRefresh {
    fn default() -> Self {
        Self {
            retry_after: Duration::from_secs(5),
            keep_for: Duration::from_secs(60 * 60),
        }
    }
}

impl Authenticator {
    pub fn new(trusted: Vec<TrustedIssuer>, refresh: KeyRefresh) -> Result<Self, reqwest::Error> {
        let http = Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .redirect(Policy::none())
            .build()?;
        let issuers = trusted
            .into_iter()
            .map(|trusted| Issuer {
                trusted,
                keys: RwLock::default(),
                last_attempt: Mutex::default(),
            })
            .collect();
        Ok(Self {
            http,
            refresh,
            issuers: Arc::new(issuers),
            asked_about: Arc::default(),
        })
    }

    pub(crate) fn issuers(&self) -> Vec<String> {
        self.issuers
            .iter()
            .map(|issuer| issuer.trusted.issuer.clone())
            .collect()
    }

    pub async fn identify(&self, token: &str) -> Result<Identity, AuthError> {
        let header = decode_header(token).map_err(|_| AuthError::InvalidToken)?;
        if !is_signed_access_token(&header) {
            return Err(AuthError::InvalidToken);
        }
        let claimed: IssuerClaim = insecure_decode(token)
            .map_err(|_| AuthError::InvalidToken)?
            .claims;
        let issuer = self
            .issuers
            .iter()
            .find(|issuer| issuer.trusted.issuer == claimed.iss)
            .ok_or(AuthError::InvalidToken)?;
        let key_id = header.kid.as_deref().ok_or(AuthError::InvalidToken)?;
        let key = self.key(issuer, key_id).await?;
        let claims = verified_claims(token, &header, &key, &issuer.trusted)
            .ok_or(AuthError::InvalidToken)?;
        Identity::from_claims(claims, &issuer.trusted.issuer).ok_or(AuthError::InvalidToken)
    }

    async fn key(&self, issuer: &Issuer, key_id: &str) -> Result<Jwk, AuthError> {
        let known = issuer.keys.read().await.find(key_id);
        match known {
            Some(key)
                if issuer
                    .keys
                    .read()
                    .await
                    .are_newer_than(self.refresh.keep_for) =>
            {
                Ok(key)
            }
            Some(key) => {
                let Ok(last_attempt) = issuer.last_attempt.try_lock() else {
                    return Ok(key);
                };
                self.refresh_keys(issuer, last_attempt).await;
                issuer.keys.read().await.find_or_explain(key_id)
            }
            None => {
                let last_attempt = issuer.last_attempt.lock().await;
                if let Some(key) = issuer.keys.read().await.find(key_id) {
                    return Ok(key);
                }
                self.refresh_keys(issuer, last_attempt).await;
                issuer.keys.read().await.find_or_explain(key_id)
            }
        }
    }

    async fn refresh_keys(
        &self,
        issuer: &Issuer,
        mut last_attempt: MutexGuard<'_, Option<Instant>>,
    ) {
        if last_attempt.is_some_and(|moment| moment.elapsed() < self.refresh.retry_after) {
            return;
        }
        match self.fetch_keys(&issuer.trusted.issuer).await {
            Ok(known) => {
                *issuer.keys.write().await = Keys {
                    known,
                    refreshed: Some(Instant::now()),
                };
            }
            Err(error) => {
                tracing::warn!(%error, issuer = issuer.trusted.issuer, "cannot fetch signing keys");
            }
        }
        *last_attempt = Some(Instant::now());
    }

    async fn fetch_keys(&self, issuer: &str) -> Result<Vec<Jwk>, FetchError> {
        let discovery = self.discover(issuer).await?;
        if !Url::parse(&discovery.jwks_uri).is_ok_and(|url| is_private_to_us(&url)) {
            return Err(FetchError::NotHttps);
        }
        let published: PublishedKeys = answer_to(self.http.get(&discovery.jwks_uri)).await?;
        Ok(published
            .keys
            .into_iter()
            .filter_map(|key| serde_json::from_value(key).ok())
            .collect())
    }

    async fn discover(&self, issuer: &str) -> Result<Discovery, FetchError> {
        let base = issuer.trim_end_matches('/');
        let page = format!("{base}/.well-known/openid-configuration");
        let discovery: Discovery = answer_to(self.http.get(page)).await?;
        if discovery.issuer != issuer {
            return Err(FetchError::OtherIssuer);
        }
        Ok(discovery)
    }

    pub async fn is_time_to_ask_about(&self, identity: &Identity) -> bool {
        if identity.kind == UserKind::Script {
            return false;
        }
        let question = Question {
            issuer: identity.issuer.clone(),
            external_id: identity.external_id.clone(),
            with_picture: identity.may(PROFILE),
        };
        let mut asked = self.asked_about.lock().await;
        let is_known = asked
            .get(&question)
            .is_some_and(|moment| moment.elapsed() < self.refresh.keep_for);
        if !is_known {
            asked.insert(question, Instant::now());
        }
        !is_known
    }

    pub async fn profile(&self, identity: &Identity, token: &str) -> Option<Profile> {
        match self.fetch_profile(identity, token).await {
            Ok(profile) => profile,
            Err(error) => {
                tracing::warn!(%error, issuer = identity.issuer, "cannot ask who a person is");
                None
            }
        }
    }

    async fn fetch_profile(
        &self,
        identity: &Identity,
        token: &str,
    ) -> Result<Option<Profile>, FetchError> {
        let Some(endpoint) = self.discover(&identity.issuer).await?.userinfo_endpoint else {
            return Ok(None);
        };
        if !Url::parse(&endpoint).is_ok_and(|url| is_private_to_us(&url)) {
            return Err(FetchError::NotHttps);
        }
        let info: Userinfo = answer_to(self.http.get(endpoint).bearer_auth(token)).await?;
        if info.sub != identity.external_id {
            return Err(FetchError::OtherPerson);
        }
        let address = info
            .picture
            .and_then(|address| Url::parse(&address).ok())
            .filter(|url| is_at_the_same_place(url, &identity.issuer));
        let picture = match address {
            _ if !identity.may(PROFILE) => PictureNews::NotForThisApp,
            Some(url) => PictureNews::At(url),
            None => PictureNews::None,
        };
        Ok(Some(Profile {
            name: info.name.and_then(|name| name.try_into().ok()),
            picture,
        }))
    }

    pub async fn picture(&self, address: Url, token: &str) -> Option<Picture> {
        match self.fetch_picture(address, token).await {
            Ok(picture) => Some(picture),
            Err(error) => {
                tracing::warn!(%error, "cannot use the picture of a person");
                None
            }
        }
    }

    async fn fetch_picture(&self, address: Url, token: &str) -> Result<Picture, FetchError> {
        let request = self.http.get(address).bearer_auth(token).send().await;
        let mut response = request
            .and_then(Response::error_for_status)
            .map_err(reqwest::Error::without_url)?;
        let mut bytes = Vec::new();
        while let Some(part) = response
            .chunk()
            .await
            .map_err(reqwest::Error::without_url)?
        {
            if bytes.len() + part.len() > Picture::LARGEST {
                return Err(NotAPicture::TooLarge.into());
            }
            bytes.extend_from_slice(&part);
        }
        Ok(Picture::try_from(bytes)?)
    }
}

fn is_at_the_same_place(url: &Url, issuer: &str) -> bool {
    Url::parse(issuer).is_ok_and(|issuer| issuer.origin() == url.origin())
}

async fn answer_to<T: DeserializeOwned>(request: RequestBuilder) -> Result<T, reqwest::Error> {
    request.send().await?.error_for_status()?.json().await
}

fn is_signed_access_token(header: &Header) -> bool {
    let is_access_token = header.typ.as_deref().is_some_and(|kind| {
        ACCESS_TOKEN_TYPES
            .iter()
            .any(|expected| expected.eq_ignore_ascii_case(kind))
    });
    is_access_token && header.alg.family() != AlgorithmFamily::Hmac
}

fn verified_claims(
    token: &str,
    header: &Header,
    key: &Jwk,
    trusted: &TrustedIssuer,
) -> Option<Claims> {
    let is_for_this_algorithm = key
        .common
        .key_algorithm
        .is_none_or(|algorithm| algorithm == KeyAlgorithm::from(header.alg));
    if !is_for_this_algorithm {
        return None;
    }
    let mut validation = Validation::new(header.alg);
    validation.set_issuer(&[&trusted.issuer]);
    validation.set_audience(&trusted.audiences);
    validation.set_required_spec_claims(&["exp", "iss", "aud"]);
    validation.validate_nbf = true;
    validation.leeway = CLOCK_SKEW_SECONDS;
    let key = DecodingKey::from_jwk(key).ok()?;
    decode(token, &key, &validation)
        .ok()
        .map(|token| token.claims)
}

impl Keys {
    fn find(&self, id: &str) -> Option<Jwk> {
        self.known
            .iter()
            .find(|key| key.common.key_id.as_deref() == Some(id))
            .cloned()
    }

    fn find_or_explain(&self, id: &str) -> Result<Jwk, AuthError> {
        match self.refreshed {
            Some(_) => self.find(id).ok_or(AuthError::InvalidToken),
            None => Err(AuthError::SignInUnavailable),
        }
    }

    fn are_newer_than(&self, age: Duration) -> bool {
        self.refreshed.is_some_and(|moment| moment.elapsed() < age)
    }
}

impl Identity {
    fn from_claims(claims: Claims, issuer: &str) -> Option<Self> {
        let (kind, external_id) = match (claims.sub, claims.client_id) {
            (Some(subject), Some(client)) if subject == client => (UserKind::Script, client),
            (Some(subject), _) => (UserKind::Person, subject),
            (None, Some(client)) => (UserKind::Script, client),
            (None, None) => return None,
        };
        Some(Self {
            issuer: issuer.to_owned(),
            kind,
            email: claims.email.filter(|_| claims.email_verified),
            external_id,
            scopes: claims.scope.split(' ').map(str::to_owned).collect(),
        })
    }

    pub fn may(&self, scope: &str) -> bool {
        self.scopes.contains(scope)
    }
}

#[derive(Debug)]
enum FetchError {
    Request(reqwest::Error),
    OtherIssuer,
    OtherPerson,
    NotHttps,
    Picture(NotAPicture),
}

impl From<NotAPicture> for FetchError {
    fn from(error: NotAPicture) -> Self {
        Self::Picture(error)
    }
}

impl From<reqwest::Error> for FetchError {
    fn from(error: reqwest::Error) -> Self {
        Self::Request(error)
    }
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Request(error) => error.fmt(f),
            Self::Picture(error) => error.fmt(f),
            Self::OtherIssuer => f.write_str("the discovery document names another issuer"),
            Self::OtherPerson => f.write_str("the answer is about another person"),
            Self::NotHttps => f.write_str("the sign-in server gave an address without https"),
        }
    }
}

impl TryFrom<IssuerSettings> for TrustedIssuer {
    type Error = InvalidSignIn;

    fn try_from(settings: IssuerSettings) -> Result<Self, InvalidSignIn> {
        Self::new(&settings.issuer, settings.audiences)
    }
}

impl fmt::Display for InvalidSignIn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotAUrl => "that is not a URL",
            Self::NotHttps => "the address must use https",
            Self::NoAudience => "the issuer needs at least one audience",
            Self::NotTheMcpPath => "the MCP address must end in /mcp",
            Self::SharedAudience => "the MCP address cannot be an audience for the REST API",
            Self::HttpClient(_) => "cannot set up the HTTP client",
        })
    }
}

impl std::error::Error for InvalidSignIn {}
