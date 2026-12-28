use serde::Serialize;
use utoipa::ToSchema;

use crate::{CalendarId, Refusal, Title, UserId};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Calendar {
    pub id: CalendarId,
    pub owner: UserId,
    pub name: Title,
    pub shared: bool,
}

impl Calendar {
    pub fn is_visible_to(&self, user: UserId) -> bool {
        self.shared || self.owner == user
    }

    pub fn check_may_change(&self, user: UserId) -> Result<(), Refusal> {
        if self.owner == user {
            Ok(())
        } else if self.is_visible_to(user) {
            Err(Refusal::NotAllowed)
        } else {
            Err(Refusal::NotFound)
        }
    }
}
