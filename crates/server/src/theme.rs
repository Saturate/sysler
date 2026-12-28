use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    Freesia,
    Clementine,
}

impl Theme {
    pub fn name(self) -> &'static str {
        match self {
            Self::Freesia => "freesia",
            Self::Clementine => "clementine",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        [Self::Freesia, Self::Clementine]
            .into_iter()
            .find(|theme| theme.name() == name)
    }
}
