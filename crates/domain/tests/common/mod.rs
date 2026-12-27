#![allow(
    dead_code,
    reason = "each test file uses its own part of these helpers"
)]
#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

use domain::{
    Action, ActionId, Due, Edit, NotesText, Outcome, ProjectId, Refusal, Role, State, Submission,
    TaskId, Title, UserId, Zone,
};
use jiff::{Timestamp, civil::Date};
use uuid::Uuid;

pub fn action_id(n: u128) -> ActionId {
    ActionId::from(Uuid::from_u128(n))
}

pub fn task_id(n: u128) -> TaskId {
    TaskId::from(Uuid::from_u128(n))
}

pub fn allan() -> UserId {
    UserId::from(Uuid::from_u128(1))
}

pub fn partner() -> UserId {
    UserId::from(Uuid::from_u128(2))
}

pub fn project_id(n: u128) -> ProjectId {
    ProjectId::from(Uuid::from_u128(n))
}

pub fn home() -> State {
    let mut state = State::default();
    let create = Action::CreateProject {
        project: project_id(1),
        name: title("Home"),
    };
    let share = Action::SetMember {
        project: project_id(1),
        user: partner(),
        role: Role::Editor,
    };
    submit(&mut state, 1001, create).unwrap();
    submit(&mut state, 1002, share).unwrap();
    state
}

pub fn notes(text: &str) -> NotesText {
    NotesText::new(text).unwrap()
}

pub fn title(text: &str) -> Title {
    Title::new(text).unwrap()
}

pub fn edit<T>(seen: T, to: T) -> Edit<T> {
    Edit { seen, to }
}

pub fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

pub fn copenhagen() -> Zone {
    Zone::named("Europe/Copenhagen").unwrap()
}

pub fn all_day(date: &str) -> Due {
    Due {
        date: date.parse::<Date>().unwrap(),
        time: None,
        zone: copenhagen(),
    }
}

pub fn due_at(date: &str, time: &str) -> Due {
    Due {
        time: Some(time.parse().unwrap()),
        ..all_day(date)
    }
}

pub const NOON: &str = "2027-01-05T12:00:00Z";

pub fn submission(id: u128, actor: UserId, action: Action) -> Submission {
    Submission {
        id: action_id(id),
        actor,
        at: at(NOON),
        action,
    }
}

pub fn submit(state: &mut State, id: u128, action: Action) -> Result<Outcome, Refusal> {
    state.apply(submission(id, allan(), action))
}
