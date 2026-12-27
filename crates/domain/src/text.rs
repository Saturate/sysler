use std::fmt;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "String", into = "String")]
#[schema(value_type = String, min_length = 1, max_length = 500)]
pub struct Title(String);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "String", into = "String")]
#[schema(value_type = String, max_length = 50_000)]
pub struct NotesText(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidText {
    Blank,
    TooLong { limit: usize },
    HasNullCharacter,
}

impl Title {
    pub const MAX_CHARS: usize = 500;

    pub fn new(text: &str) -> Result<Self, InvalidText> {
        let text = text.trim();
        if text.is_empty() {
            return Err(InvalidText::Blank);
        }
        check(text, Self::MAX_CHARS)?;
        Ok(Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl NotesText {
    pub const MAX_CHARS: usize = 50_000;

    pub fn new(text: &str) -> Result<Self, InvalidText> {
        check(text, Self::MAX_CHARS)?;
        Ok(Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn check(text: &str, limit: usize) -> Result<(), InvalidText> {
    if text.chars().count() > limit {
        return Err(InvalidText::TooLong { limit });
    }
    if text.contains('\0') {
        return Err(InvalidText::HasNullCharacter);
    }
    Ok(())
}

impl TryFrom<String> for Title {
    type Error = InvalidText;

    fn try_from(text: String) -> Result<Self, InvalidText> {
        Self::new(&text)
    }
}

impl From<Title> for String {
    fn from(title: Title) -> Self {
        title.0
    }
}

impl TryFrom<String> for NotesText {
    type Error = InvalidText;

    fn try_from(text: String) -> Result<Self, InvalidText> {
        Self::new(&text)
    }
}

impl From<NotesText> for String {
    fn from(text: NotesText) -> Self {
        text.0
    }
}

impl fmt::Display for InvalidText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Blank => f.write_str("the text cannot be blank"),
            Self::TooLong { limit } => write!(f, "the text can have at most {limit} characters"),
            Self::HasNullCharacter => f.write_str("the text cannot contain a null character"),
        }
    }
}

impl std::error::Error for InvalidText {}
