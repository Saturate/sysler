use std::fmt;

use jiff::{Timestamp, civil::Date, tz::TimeZone};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "String", into = "String")]
#[schema(value_type = String, example = "Europe/Copenhagen")]
pub struct Zone(TimeZone);

const NAME_WHEN_MISSING: &str = "Etc/Unknown";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnknownZone;

impl Zone {
    pub fn named(name: &str) -> Result<Self, UnknownZone> {
        let rules = TimeZone::get(name).map_err(|_| UnknownZone)?;
        match rules.iana_name() {
            Some(name) if name != NAME_WHEN_MISSING => Ok(Self(rules)),
            _ => Err(UnknownZone),
        }
    }

    pub fn name(&self) -> &str {
        self.0.iana_name().unwrap_or(NAME_WHEN_MISSING)
    }

    pub fn date_at(&self, moment: Timestamp) -> Date {
        self.0.to_datetime(moment).date()
    }

    pub fn rules(&self) -> &TimeZone {
        &self.0
    }
}

impl TryFrom<String> for Zone {
    type Error = UnknownZone;

    fn try_from(name: String) -> Result<Self, UnknownZone> {
        Self::named(&name)
    }
}

impl From<Zone> for String {
    fn from(zone: Zone) -> Self {
        zone.name().to_owned()
    }
}

impl fmt::Display for UnknownZone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unknown time zone, use a name such as Europe/Copenhagen")
    }
}

impl std::error::Error for UnknownZone {}
