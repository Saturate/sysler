use std::{collections::BTreeMap, fmt};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{ColumnId, LabelId, Title};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Board {
    #[schema(value_type = HashMap<String, Column>)]
    pub columns: BTreeMap<ColumnId, Column>,
    #[schema(value_type = HashMap<String, String>)]
    pub labels: BTreeMap<LabelId, Title>,
    #[serde(default)]
    #[schema(required = true)]
    pub done_column: Option<ColumnId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Column {
    pub name: Title,
    pub rank: Rank,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    pub column: Option<ColumnId>,
    pub rank: Rank,
}

#[derive(
    Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schema(value_type = String, max_length = 200, pattern = "^[0-9a-z]*$")]
pub struct Rank(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidRank;

impl Board {
    pub(crate) fn is_done_column(&self, column: Option<ColumnId>) -> bool {
        column.is_some() && column == self.done_column
    }

    pub fn label_named(&self, typed: &Title) -> Option<LabelId> {
        let same = |name: &Title| name.as_str().to_lowercase().replace(['-', '_'], " ");
        let wanted = same(typed);
        let mut labels = self.labels.iter();
        labels
            .find(|(_, name)| same(name) == wanted)
            .map(|(id, _)| *id)
    }

    pub(crate) fn first_open_place(&self) -> Placement {
        let column = self
            .columns
            .iter()
            .filter(|(id, _)| Some(**id) != self.done_column)
            .min_by_key(|(id, column)| (&column.rank, **id))
            .map(|(id, _)| *id);
        Placement {
            column,
            rank: Rank::default(),
        }
    }
}

impl Rank {
    pub const MAX_CHARS: usize = 200;
    const DIGITS: &str = "0123456789abcdefghijklmnopqrstuvwxyz";

    pub fn between(left: Option<&Self>, right: Option<&Self>) -> Option<Self> {
        let digit = |rank: Option<&Self>, position: usize| {
            let byte = *rank?.0.as_bytes().get(position)?;
            Self::DIGITS.bytes().position(|digit| digit == byte)
        };
        let mut text = String::new();
        let mut is_level_with_right = right.is_some();
        for position in 0..Self::MAX_CHARS {
            let low = digit(left, position).unwrap_or_default();
            let high = if is_level_with_right {
                digit(right, position)?
            } else {
                Self::DIGITS.len()
            };
            let gap = high.checked_sub(low)?;
            let next = low + gap / 2;
            text.push(Self::DIGITS.chars().nth(next)?);
            if gap > 1 {
                return Some(Self(text));
            }
            is_level_with_right &= gap == 0;
        }
        None
    }

    pub fn new(text: &str) -> Result<Self, InvalidRank> {
        let is_sortable = text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte.is_ascii_lowercase());
        if !is_sortable || text.len() > Self::MAX_CHARS {
            return Err(InvalidRank);
        }
        Ok(Self(text.to_owned()))
    }
}

impl TryFrom<String> for Rank {
    type Error = InvalidRank;

    fn try_from(text: String) -> Result<Self, InvalidRank> {
        Self::new(&text)
    }
}

impl From<Rank> for String {
    fn from(rank: Rank) -> Self {
        rank.0
    }
}

impl fmt::Display for InvalidRank {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a rank has at most {} digits and lowercase letters",
            Rank::MAX_CHARS
        )
    }
}

impl std::error::Error for InvalidRank {}
