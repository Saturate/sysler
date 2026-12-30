use std::{collections::BTreeSet, fmt};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{Project, UserId};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "PeopleTakingTurns")]
pub struct Turns {
    #[schema(min_items = 2)]
    order: Vec<UserId>,
    now: UserId,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PeopleTakingTurns {
    order: Vec<UserId>,
    now: UserId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidTurns(&'static str);

impl Turns {
    pub fn new(order: Vec<UserId>, now: UserId) -> Result<Self, InvalidTurns> {
        let different: BTreeSet<_> = order.iter().collect();
        if different.len() != order.len() {
            return Err(InvalidTurns("a person has one place in the order"));
        }
        if order.len() < 2 {
            return Err(InvalidTurns("it takes at least two people to take turns"));
        }
        if !order.contains(&now) {
            return Err(InvalidTurns("the turn belongs to somebody in the order"));
        }
        Ok(Self { order, now })
    }

    pub fn order(&self) -> &[UserId] {
        &self.order
    }

    pub fn now(&self) -> UserId {
        self.now
    }

    pub fn next(&self, project: &Project) -> Option<UserId> {
        self.after_now()
            .find(|user| project.lets_change_tasks(*user))
    }

    pub(crate) fn given_to(&self, now: UserId) -> Self {
        Self {
            now,
            ..self.clone()
        }
    }

    pub(crate) fn within(&self, project: &Project) -> Option<Self> {
        let order = self.order.iter().copied();
        let order = order
            .filter(|user| project.lets_change_tasks(*user))
            .collect();
        let now = if project.lets_change_tasks(self.now) {
            self.now
        } else {
            self.next(project)?
        };
        Self::new(order, now).ok()
    }

    fn after_now(&self) -> impl Iterator<Item = UserId> {
        let place = self.order.iter().position(|user| *user == self.now);
        let later = self.order.iter().skip(place.map_or(0, |place| place + 1));
        later.chain(&self.order).copied().take(self.order.len())
    }
}

impl TryFrom<PeopleTakingTurns> for Turns {
    type Error = InvalidTurns;

    fn try_from(people: PeopleTakingTurns) -> Result<Self, InvalidTurns> {
        Self::new(people.order, people.now)
    }
}

impl fmt::Display for InvalidTurns {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for InvalidTurns {}
