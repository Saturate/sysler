use std::{error::Error, net::IpAddr, time::Duration};

use reqwest::{
    Client, Response, StatusCode,
    header::{ACCEPT, LOCATION},
};
use serde::{Deserialize, Serialize};
use tokio::time::timeout;
use utoipa::ToSchema;

use crate::{
    calendar_link::CalendarLink,
    outside::{NoPublicAddress, OutsideSettings},
    public_address::is_public,
};

const LARGEST_FILE: usize = 10 * 1024 * 1024;
const MOST_REDIRECTS: usize = 5;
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

#[derive(Clone)]
pub struct CalendarClient {
    http: Client,
    time_limit: Duration,
}

impl CalendarClient {
    pub fn new(settings: OutsideSettings) -> Result<Self, reqwest::Error> {
        let time_limit = settings.time_limit;
        let http = settings.client().user_agent("calendar-reader").build()?;
        Ok(Self { http, time_limit })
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
