use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidTitle {
    Blank,
    TooLong,
}

impl Title {
    pub const MAX_CHARS: usize = 500;

    pub fn new(text: &str) -> Result<Self, InvalidTitle> {
        let text = text.trim();
        if text.is_empty() {
            return Err(InvalidTitle::Blank);
        }
        if text.chars().count() > Self::MAX_CHARS {
            return Err(InvalidTitle::TooLong);
        }
        Ok(Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for InvalidTitle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Blank => write!(f, "a title cannot be blank"),
            Self::TooLong => write!(
                f,
                "a title can have at most {} characters",
                Title::MAX_CHARS
            ),
        }
    }
}

impl std::error::Error for InvalidTitle {}
