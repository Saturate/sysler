use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{ChecklistItemId, Swap, Title};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ChecklistItem {
    pub id: ChecklistItemId,
    pub text: Title,
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ChecklistChange {
    pub item: ChecklistItemId,
    pub position: usize,
    pub swap: Swap<Option<ChecklistItem>>,
}

impl ChecklistChange {
    pub(crate) fn inverse(&self) -> Self {
        Self {
            swap: self.swap.inverse(),
            ..self.clone()
        }
    }

    pub(crate) fn starts_from(&self, items: &[ChecklistItem]) -> bool {
        items.iter().find(|item| item.id == self.item) == self.swap.from.as_ref()
    }

    pub(crate) fn apply_to(&self, items: &mut Vec<ChecklistItem>) {
        items.retain(|item| item.id != self.item);
        if let Some(item) = &self.swap.to {
            items.insert(self.position.min(items.len()), item.clone());
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ChecklistMove {
    pub item: ChecklistItemId,
    pub position: Swap<usize>,
}

impl ChecklistMove {
    pub(crate) fn inverse(&self) -> Self {
        Self {
            item: self.item,
            position: self.position.inverse(),
        }
    }

    pub(crate) fn starts_from(&self, items: &[ChecklistItem]) -> bool {
        items.iter().position(|item| item.id == self.item) == Some(self.position.from)
    }

    pub(crate) fn apply_to(&self, items: &mut Vec<ChecklistItem>) {
        if let Some(from) = items.iter().position(|item| item.id == self.item) {
            let item = items.remove(from);
            items.insert(self.position.to.min(items.len()), item);
        }
    }
}
