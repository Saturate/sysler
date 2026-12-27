use std::{fmt, time::Duration};

use reqwest::{Client, StatusCode, Url, redirect::Policy};
use serde::Serialize;

use crate::auth::is_private_to_us;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct Ntfy {
    http: Client,
    server: Url,
    token: Option<String>,
}

#[derive(Debug)]
pub enum InvalidNtfy {
    NotAUrl,
    NotHttps,
    NotTheRoot,
    HttpClient(reqwest::Error),
}

#[derive(Debug)]
pub enum NotSent {
    NoAnswer(reqwest::Error),
    Answered(StatusCode),
}

#[derive(Serialize)]
pub struct Message<'a> {
    pub topic: &'a str,
    pub title: String,
    pub message: String,
}

impl Ntfy {
    pub fn new(server: &str, token: Option<String>) -> Result<Self, InvalidNtfy> {
        let server = Url::parse(server).map_err(|_| InvalidNtfy::NotAUrl)?;
        if !is_private_to_us(&server) {
            return Err(InvalidNtfy::NotHttps);
        }
        let mut root = server.clone();
        root.set_path("/");
        root.set_query(None);
        root.set_fragment(None);
        let is_without_a_login = server.username().is_empty() && server.password().is_none();
        if server != root || !is_without_a_login {
            return Err(InvalidNtfy::NotTheRoot);
        }
        let http = Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .redirect(Policy::none())
            .build()
            .map_err(InvalidNtfy::HttpClient)?;
        Ok(Self {
            http,
            server,
            token,
        })
    }

    pub(crate) fn server(&self) -> &str {
        self.server.as_str()
    }

    pub(crate) async fn send(&self, message: &Message<'_>) -> Result<(), NotSent> {
        let mut request = self.http.post(self.server.clone()).json(message);
        if let Some(token) = &self.token {
            request = request.bearer_auth(token);
        }
        let response = request
            .send()
            .await
            .map_err(|error| NotSent::NoAnswer(error.without_url()))?;
        match response.status() {
            status if status.is_success() => Ok(()),
            status => Err(NotSent::Answered(status)),
        }
    }
}

impl fmt::Display for InvalidNtfy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotAUrl => "NTFY_URL is not a URL",
            Self::NotHttps => "NTFY_URL must use https",
            Self::NotTheRoot => "NTFY_URL must be the server alone, without a path or login",
            Self::HttpClient(_) => "cannot set up the HTTP client",
        })
    }
}

impl std::error::Error for InvalidNtfy {}

impl fmt::Display for NotSent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAnswer(error) => write!(f, "no answer: {error}"),
            Self::Answered(status) => write!(f, "ntfy answered {status}"),
        }
    }
}
