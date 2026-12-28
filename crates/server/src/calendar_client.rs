use std::{
    error::Error,
    fmt, io,
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::Duration,
};

use reqwest::{
    Certificate, Client, Response, StatusCode,
    dns::{Addrs, Name, Resolve, Resolving},
    header::{ACCEPT, LOCATION},
    redirect::Policy,
};
use serde::{Deserialize, Serialize};
use tokio::{net::lookup_host, time::timeout};
use utoipa::ToSchema;

use crate::{calendar_link::CalendarLink, public_address::is_public};

const LARGEST_FILE: usize = 10 * 1024 * 1024;
const MOST_REDIRECTS: usize = 5;
const TIME_LIMIT: Duration = Duration::from_secs(30);
const FIRST_LINE: &str = "BEGIN:VCALENDAR";
const LAST_LINE: &str = "END:VCALENDAR";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    LinkUnreadable,
    NotPublic,
    NoAnswer,
    TooSlow,
    LinkNotAccepted,
    ServerTrouble,
    TooManyRedirects,
    UnsafeRedirect,
    TooLarge,
    NotACalendar,
}

pub struct FetchSettings {
    pub names: Arc<dyn Resolve>,
    pub also_allowed: Option<SocketAddr>,
    pub only_certificate: Option<Certificate>,
    pub time_limit: Duration,
}

#[derive(Clone)]
pub struct CalendarClient {
    http: Client,
    time_limit: Duration,
}

struct SystemNames;

struct PublicOnly {
    names: Arc<dyn Resolve>,
    also_allowed: Option<SocketAddr>,
}

#[derive(Debug)]
struct NoPublicAddress;

impl Default for FetchSettings {
    fn default() -> Self {
        Self {
            names: Arc::new(SystemNames),
            also_allowed: None,
            only_certificate: None,
            time_limit: TIME_LIMIT,
        }
    }
}

impl CalendarClient {
    pub fn new(settings: FetchSettings) -> Result<Self, reqwest::Error> {
        let names = PublicOnly {
            names: settings.names,
            also_allowed: settings.also_allowed,
        };
        let builder = Client::builder()
            .https_only(true)
            .no_proxy()
            .redirect(Policy::none())
            .pool_max_idle_per_host(0)
            .user_agent("calendar-reader")
            .dns_resolver(Arc::new(names));
        let builder = match settings.only_certificate {
            Some(certificate) => builder.tls_certs_only([certificate]),
            None => builder,
        };
        Ok(Self {
            http: builder.build()?,
            time_limit: settings.time_limit,
        })
    }

    pub async fn fetch(&self, link: &CalendarLink) -> Result<String, Problem> {
        timeout(self.time_limit, self.follow(link.clone()))
            .await
            .unwrap_or(Err(Problem::TooSlow))
    }

    async fn follow(&self, mut link: CalendarLink) -> Result<String, Problem> {
        for _ in 0..=MOST_REDIRECTS {
            if names_a_private_address(&link) {
                return Err(Problem::NotPublic);
            }
            let request = self.http.get(link.url().clone());
            let response = request
                .header(ACCEPT, "text/calendar")
                .send()
                .await
                .map_err(|error| problem_of(&error))?;
            match response.status() {
                status if status.is_redirection() => link = next(&link, &response)?,
                StatusCode::OK => return read(response).await,
                status if status.is_client_error() => return Err(Problem::LinkNotAccepted),
                _ => return Err(Problem::ServerTrouble),
            }
        }
        Err(Problem::TooManyRedirects)
    }
}

fn names_a_private_address(link: &CalendarLink) -> bool {
    let host = link.url().host_str().unwrap_or_default();
    let number = host.trim_start_matches('[').trim_end_matches(']');
    number
        .parse::<IpAddr>()
        .is_ok_and(|address| !is_public(address))
}

fn next(from: &CalendarLink, response: &Response) -> Result<CalendarLink, Problem> {
    let to = response
        .headers()
        .get(LOCATION)
        .and_then(|to| to.to_str().ok())
        .ok_or(Problem::ServerTrouble)?;
    let to = from.url().join(to).map_err(|_| Problem::UnsafeRedirect)?;
    CalendarLink::new(to.as_str()).map_err(|_| Problem::UnsafeRedirect)
}

async fn read(mut response: Response) -> Result<String, Problem> {
    let mut file = Vec::new();
    while let Some(part) = response.chunk().await.map_err(|error| problem_of(&error))? {
        if file.len() + part.len() > LARGEST_FILE {
            return Err(Problem::TooLarge);
        }
        file.extend_from_slice(&part);
    }
    let file = String::from_utf8_lossy(&file).into_owned();
    if is_a_whole_calendar(&file) {
        Ok(file)
    } else {
        Err(Problem::NotACalendar)
    }
}

fn is_a_whole_calendar(file: &str) -> bool {
    let text = file.trim_start_matches('\u{feff}').trim();
    let first = text.lines().next().unwrap_or_default().trim();
    let last = text.lines().next_back().unwrap_or_default().trim();
    first.eq_ignore_ascii_case(FIRST_LINE) && last.eq_ignore_ascii_case(LAST_LINE)
}

fn problem_of(error: &reqwest::Error) -> Problem {
    let mut cause: Option<&(dyn Error + 'static)> = Some(error);
    while let Some(current) = cause {
        if current.is::<NoPublicAddress>() {
            return Problem::NotPublic;
        }
        cause = current.source();
    }
    Problem::NoAnswer
}

impl Resolve for SystemNames {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let found: Addrs = Box::new(
                lookup_host((name.as_str(), 0))
                    .await?
                    .collect::<Vec<_>>()
                    .into_iter(),
            );
            Ok(found)
        })
    }
}

impl Resolve for PublicOnly {
    fn resolve(&self, name: Name) -> Resolving {
        let (found, also_allowed) = (self.names.resolve(name), self.also_allowed);
        Box::pin(async move {
            let found: Vec<SocketAddr> = found.await?.collect();
            if found.is_empty() {
                return Err(io::Error::from(io::ErrorKind::NotFound).into());
            }
            let public: Vec<SocketAddr> = found
                .into_iter()
                .filter(|address| is_public(address.ip()) || Some(*address) == also_allowed)
                .collect();
            if public.is_empty() {
                return Err(NoPublicAddress.into());
            }
            let public: Addrs = Box::new(public.into_iter());
            Ok(public)
        })
    }
}

impl fmt::Display for NoPublicAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the name has no public address")
    }
}

impl Error for NoPublicAddress {}
