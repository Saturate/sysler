use std::{fmt, sync::Arc};

use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use domain::{CalendarId, UserId};
use reqwest::Url;
use serde::Deserialize;
use utoipa::ToSchema;

const LONGEST_LINK: usize = 2048;

#[derive(Clone, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(try_from = "String")]
#[schema(value_type = String, max_length = 2048, example = "https://calendar.example.com/private/calendar.ics")]
pub struct CalendarLink(Url);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidLink {
    TooLong,
    NotALink,
    NotHttps,
    HasALogin,
}

#[derive(Clone)]
pub struct CalendarKey(Arc<RandomizedNonceKey>);

#[derive(Clone, Copy)]
enum Kind {
    Link,
    File,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SealError {
    CannotSeal,
    CannotOpen,
}

impl CalendarLink {
    pub fn new(link: &str) -> Result<Self, InvalidLink> {
        let link = link.trim();
        if link.len() > LONGEST_LINK {
            return Err(InvalidLink::TooLong);
        }
        let https = match link.split_once("://") {
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("webcal") => {
                format!("https://{rest}")
            }
            _ => link.to_owned(),
        };
        let url = Url::parse(&https).map_err(|_| InvalidLink::NotALink)?;
        if url.scheme() != "https" {
            return Err(InvalidLink::NotHttps);
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(InvalidLink::HasALogin);
        }
        Ok(Self(url))
    }

    pub(crate) fn url(&self) -> &Url {
        &self.0
    }
}

impl CalendarKey {
    pub fn new(hexadecimal: &str) -> Result<Self, InvalidKey> {
        if hexadecimal.len() != 64 || !hexadecimal.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(InvalidKey);
        }
        let (first, second) = hexadecimal.split_at(32);
        let half = |digits| u128::from_str_radix(digits, 16).map_err(|_| InvalidKey);
        let bytes = [half(first)?.to_be_bytes(), half(second)?.to_be_bytes()].concat();
        let key = RandomizedNonceKey::new(&AES_256_GCM, &bytes).map_err(|_| InvalidKey)?;
        Ok(Self(Arc::new(key)))
    }

    pub fn seal(
        &self,
        link: &CalendarLink,
        calendar: CalendarId,
        owner: UserId,
    ) -> Result<Vec<u8>, SealError> {
        self.seal_text(link.0.as_str(), &belonging(Kind::Link, calendar, owner))
    }

    pub fn seal_file(
        &self,
        file: &str,
        calendar: CalendarId,
        owner: UserId,
    ) -> Result<Vec<u8>, SealError> {
        self.seal_text(file, &belonging(Kind::File, calendar, owner))
    }

    pub fn open(
        &self,
        sealed: &[u8],
        calendar: CalendarId,
        owner: UserId,
    ) -> Result<CalendarLink, SealError> {
        let link = self.open_text(sealed, &belonging(Kind::Link, calendar, owner))?;
        CalendarLink::new(&link).map_err(|_| SealError::CannotOpen)
    }

    pub fn open_file(
        &self,
        sealed: &[u8],
        calendar: CalendarId,
        owner: UserId,
    ) -> Result<String, SealError> {
        self.open_text(sealed, &belonging(Kind::File, calendar, owner))
    }

    fn seal_text(&self, text: &str, belonging: &[u8]) -> Result<Vec<u8>, SealError> {
        let mut text = text.as_bytes().to_vec();
        let nonce = self
            .0
            .seal_in_place_append_tag(Aad::from(belonging), &mut text)
            .map_err(|_| SealError::CannotSeal)?;
        Ok([nonce.as_ref().as_slice(), &text].concat())
    }

    fn open_text(&self, sealed: &[u8], belonging: &[u8]) -> Result<String, SealError> {
        let (nonce, text) = sealed
            .split_at_checked(NONCE_LEN)
            .ok_or(SealError::CannotOpen)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| SealError::CannotOpen)?;
        let mut text = text.to_vec();
        let text = self
            .0
            .open_in_place(nonce, Aad::from(belonging), &mut text)
            .map_err(|_| SealError::CannotOpen)?;
        let text = str::from_utf8(text).map_err(|_| SealError::CannotOpen)?;
        Ok(text.to_owned())
    }
}

fn belonging(kind: Kind, calendar: CalendarId, owner: UserId) -> Vec<u8> {
    let kind = match kind {
        Kind::Link => b'l',
        Kind::File => b'f',
    };
    let (calendar, owner) = (calendar.as_uuid(), owner.as_uuid());
    [&[kind], calendar.as_bytes().as_slice(), owner.as_bytes()].concat()
}

impl TryFrom<String> for CalendarLink {
    type Error = InvalidLink;

    fn try_from(link: String) -> Result<Self, InvalidLink> {
        Self::new(&link)
    }
}

impl fmt::Debug for CalendarLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CalendarLink")
    }
}

impl fmt::Display for InvalidLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooLong => "the calendar link is too long",
            Self::NotALink => "the calendar link is not a link",
            Self::NotHttps => "the calendar link must start with https:// or webcal://",
            Self::HasALogin => "the calendar link cannot hold a username or password",
        })
    }
}

impl std::error::Error for InvalidLink {}

impl fmt::Display for InvalidKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CALENDAR_KEY must be 64 hexadecimal digits, as from: openssl rand -hex 32")
    }
}

impl std::error::Error for InvalidKey {}

impl fmt::Display for SealError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::CannotSeal => "cannot encrypt a calendar link",
            Self::CannotOpen => "cannot decrypt a calendar link, was CALENDAR_KEY changed?",
        })
    }
}

impl std::error::Error for SealError {}
