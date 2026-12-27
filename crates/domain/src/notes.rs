use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{ActionId, NotesText};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Notes {
    pub current: NotesVersion,
    pub others: Vec<NotesVersion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct NotesVersion {
    pub text: NotesText,
    pub written_by: BTreeSet<ActionId>,
}

impl Notes {
    pub(crate) fn blank(created_by: ActionId) -> Self {
        Self {
            current: NotesVersion::new(created_by, NotesText::default()),
            others: Vec::new(),
        }
    }

    pub(crate) fn edited(&self, action: ActionId, based_on: ActionId, text: &NotesText) -> Self {
        let edited = NotesVersion::new(action, text.clone());
        let mut notes = self.clone();
        if notes.current.is_from(based_on) {
            notes.current = notes.current.replaced_by(edited);
        } else if let Some(other) = notes
            .others
            .iter_mut()
            .find(|other| other.is_from(based_on))
        {
            *other = other.replaced_by(edited);
        } else {
            notes.others.push(edited);
        }
        notes.without_duplicates()
    }

    pub(crate) fn resolved(
        &self,
        action: ActionId,
        resolves: &BTreeSet<ActionId>,
        text: &NotesText,
    ) -> Self {
        let merged = NotesVersion::new(action, text.clone());
        let is_resolved = |version: &NotesVersion| !version.written_by.is_disjoint(resolves);
        let mut notes = self.clone();
        notes.others.retain(|other| !is_resolved(other));
        if is_resolved(&notes.current) {
            notes.current = notes.current.replaced_by(merged);
        } else {
            notes.others.push(merged);
        }
        notes.without_duplicates()
    }

    fn without_duplicates(self) -> Self {
        let mut unique = Self {
            current: self.current,
            others: Vec::new(),
        };
        for version in self.others {
            let same_text = std::iter::once(&mut unique.current)
                .chain(&mut unique.others)
                .find(|kept| kept.text == version.text);
            match same_text {
                Some(kept) => kept.written_by.extend(version.written_by),
                None => unique.others.push(version),
            }
        }
        unique
    }
}

impl NotesVersion {
    fn new(action: ActionId, text: NotesText) -> Self {
        Self {
            text,
            written_by: BTreeSet::from([action]),
        }
    }

    pub(crate) fn is_from(&self, action: ActionId) -> bool {
        self.written_by.contains(&action)
    }

    fn replaced_by(&self, mut newer: Self) -> Self {
        if newer.text == self.text {
            newer.written_by.extend(&self.written_by);
        }
        newer
    }
}
