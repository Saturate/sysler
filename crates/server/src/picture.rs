use std::fmt;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(transparent)]
pub struct PictureId(pub Uuid);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureKind {
    Webp,
    Png,
    Jpeg,
}

#[derive(Debug, Clone)]
pub struct Picture {
    kind: PictureKind,
    bytes: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotAPicture {
    TooLarge,
    UnknownKind,
}

impl PictureKind {
    fn of(bytes: &[u8]) -> Option<Self> {
        match bytes {
            [
                b'R',
                b'I',
                b'F',
                b'F',
                _,
                _,
                _,
                _,
                b'W',
                b'E',
                b'B',
                b'P',
                ..,
            ] => Some(Self::Webp),
            [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', ..] => Some(Self::Png),
            [0xff, 0xd8, 0xff, ..] => Some(Self::Jpeg),
            _ => None,
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Self::Webp => "image/webp",
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
        }
    }
}

impl Picture {
    pub const LARGEST: usize = 512 * 1024;

    pub fn kind(&self) -> PictureKind {
        self.kind
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

impl TryFrom<Vec<u8>> for Picture {
    type Error = NotAPicture;

    fn try_from(bytes: Vec<u8>) -> Result<Self, NotAPicture> {
        if bytes.len() > Self::LARGEST {
            return Err(NotAPicture::TooLarge);
        }
        let kind = PictureKind::of(&bytes).ok_or(NotAPicture::UnknownKind)?;
        Ok(Self { kind, bytes })
    }
}

impl fmt::Display for NotAPicture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooLarge => "the picture is larger than 512 KB",
            Self::UnknownKind => "the picture is not WebP, PNG or JPEG",
        })
    }
}
