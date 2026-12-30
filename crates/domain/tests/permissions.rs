#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use std::collections::BTreeSet;

use common::*;
use domain::{
    Action, AppliesTo, Cadence, ChecklistItemId, Edit, Every, MinutesBefore, NagInterval,
    Placement, Priority, Refusal, RemindWhenUnassigned, Reminder, RepeatRule, Role, State, UserId,
};
use jiff::civil::time;
use uuid::Uuid;

fn user(n: u128) -> UserId {
    UserId::from(Uuid::from_u128(n))
}

const OWNER: u128 = 1;
const EDITOR: u128 = 2;
const VIEWER: u128 = 3;
const FORMER_MEMBER: u128 = 4;
const STRANGER: u128 = 5;
const SECOND_OWNER: u128 = 6;

fn item(n: u128) -> ChecklistItemId {
    ChecklistItemId::from(Uuid::from_u128(n))
}

fn act(state: &mut State, id: u128, actor: UserId, action: Action) {
    state.apply(submission(id, actor, action)).unwrap();
}

fn set_member(n: u128, role: Role) -> Action {
    Action::SetMember {
        project: project_id(1),
        user: user(n),
        role,
    }
}

fn add_item(n: u128) -> Action {
    Action::AddChecklistItem {
        task: task_id(1),
        item: item(n),
        text: title("Step"),
    }
}

fn shared_project() -> State {
    let mut state = State::default();
    let owner = user(OWNER);
    let create = Action::CreateProject {
        project: project_id(1),
        name: title("Home"),
    };
    act(&mut state, 1, owner, create);
    let task = Action::CreateTask {
        project: project_id(1),
        task: task_id(1),
        title: title("Water plants"),
    };
    act(&mut state, 2, owner, task);
    let due = Action::SetDue {
        task: task_id(1),
        due: edit(None, Some(all_day("2027-01-08"))),
        applies_to: AppliesTo::ThisOccurrence,
    };
    act(&mut state, 3, owner, due);
    for n in [EDITOR, VIEWER, FORMER_MEMBER] {
        act(&mut state, 10 + n, owner, set_member(n, Role::Editor));
    }
    act(&mut state, 20, owner, set_member(SECOND_OWNER, Role::Owner));
    for n in [OWNER, EDITOR, VIEWER, FORMER_MEMBER] {
        act(&mut state, 100 + n, user(n), add_item(n));
    }
    let garden = Action::CreateProject {
        project: project_id(2),
        name: title("Garden"),
    };
    act(&mut state, 40, owner, garden);
    for n in [EDITOR, VIEWER, FORMER_MEMBER] {
        let share = Action::SetMember {
            project: project_id(2),
            user: user(n),
            role: Role::Editor,
        };
        act(&mut state, 40 + n, owner, share);
    }
    act(&mut state, 50, owner, add_column(1, 1, "To do", "a"));
    act(&mut state, 51, owner, add_label(1, 1, "Urgent"));
    act(&mut state, 30, owner, set_member(VIEWER, Role::Viewer));
    let remove = Action::RemoveMember {
        project: project_id(1),
        user: user(FORMER_MEMBER),
    };
    act(&mut state, 31, owner, remove);
    state
}

struct Rule {
    lowest_role: Role,
    action: fn(actor: u128) -> Action,
}

fn rule(lowest_role: Role, action: fn(u128) -> Action) -> Rule {
    Rule {
        lowest_role,
        action,
    }
}

fn rules() -> Vec<Rule> {
    vec![
        rule(Role::Owner, |_| Action::RenameProject {
            project: project_id(1),
            name: edit(title("Home"), title("House")),
        }),
        rule(Role::Owner, |_| Action::ArchiveProject {
            project: project_id(1),
            archived: true,
        }),
        rule(Role::Owner, |_| Action::SetUnassignedReminders {
            project: project_id(1),
            remind: edit(RemindWhenUnassigned::Everyone, RemindWhenUnassigned::Nobody),
        }),
        rule(Role::Owner, |_| Action::SetWholeDayReminderTime {
            project: project_id(1),
            time: edit(time(9, 0, 0, 0), time(17, 0, 0, 0)),
        }),
        rule(Role::Owner, |_| set_member(STRANGER, Role::Viewer)),
        rule(Role::Owner, |_| Action::RemoveMember {
            project: project_id(1),
            user: user(SECOND_OWNER),
        }),
        rule(Role::Viewer, |actor| Action::RemoveMember {
            project: project_id(1),
            user: user(actor),
        }),
        rule(Role::Editor, |_| Action::CreateTask {
            project: project_id(1),
            task: task_id(2),
            title: title("Buy soil"),
        }),
        rule(Role::Editor, |_| Action::SetTitle {
            task: task_id(1),
            title: edit(title("Water plants"), title("Water cactus")),
        }),
        rule(Role::Editor, |_| Action::SetDue {
            task: task_id(1),
            due: edit(Some(all_day("2027-01-08")), None),
            applies_to: AppliesTo::ThisOccurrence,
        }),
        rule(Role::Editor, |_| Action::SetRepeat {
            task: task_id(1),
            repeat: edit(
                None,
                Some(RepeatRule::FromDue {
                    every: Every::new(1).unwrap(),
                    cadence: Cadence::Daily,
                }),
            ),
        }),
        rule(Role::Editor, |_| Action::SetTurns {
            task: task_id(1),
            turns: edit(None, None),
        }),
        rule(Role::Editor, |_| Action::SetPriority {
            task: task_id(1),
            priority: edit(Priority::Normal, Priority::High),
        }),
        rule(Role::Editor, |_| Action::SetReminder {
            task: task_id(1),
            reminder: edit(
                None,
                Some(Reminder {
                    minutes_before: MinutesBefore::new(30).unwrap(),
                    nag_every_minutes: NagInterval::new(10),
                }),
            ),
        }),
        rule(Role::Editor, |_| Action::CompleteTask {
            task: task_id(1),
            completed_at: at(NOON),
        }),
        rule(Role::Editor, |_| Action::ReopenTask { task: task_id(1) }),
        rule(Role::Editor, |_| add_item(50)),
        rule(Role::Editor, |_| Action::RenameChecklistItem {
            task: task_id(1),
            item: item(OWNER),
            text: edit(title("Step"), title("First step")),
        }),
        rule(Role::Editor, |_| Action::SetChecklistItemDone {
            task: task_id(1),
            item: item(OWNER),
            done: true,
        }),
        rule(Role::Editor, |_| Action::MoveChecklistItem {
            task: task_id(1),
            item: item(OWNER),
            after: None,
        }),
        rule(Role::Editor, |_| Action::RemoveChecklistItem {
            task: task_id(1),
            item: item(OWNER),
        }),
        rule(Role::Editor, |_| Action::EditNotes {
            task: task_id(1),
            based_on: action_id(2),
            text: notes("Twice a week"),
        }),
        rule(Role::Editor, |_| Action::ResolveNotes {
            task: task_id(1),
            resolves: BTreeSet::from([action_id(2)]),
            text: notes("Twice a week"),
        }),
        rule(Role::Editor, |_| Action::AddColumn {
            project: project_id(1),
            column: column_id(2),
            name: title("Doing"),
            rank: rank("m"),
        }),
        rule(Role::Editor, |_| Action::RenameColumn {
            project: project_id(1),
            column: column_id(1),
            name: edit(title("To do"), title("Soon")),
        }),
        rule(Role::Editor, |_| Action::MoveColumn {
            project: project_id(1),
            column: column_id(1),
            rank: edit(rank("a"), rank("z")),
        }),
        rule(Role::Editor, |_| Action::RemoveColumn {
            project: project_id(1),
            column: column_id(1),
        }),
        rule(Role::Editor, |_| Action::SetDoneColumn {
            project: project_id(1),
            column: edit(None, Some(column_id(1))),
        }),
        rule(Role::Editor, |_| Action::AddLabel {
            project: project_id(1),
            label: label_id(2),
            name: title("Outside"),
        }),
        rule(Role::Editor, |_| Action::RenameLabel {
            project: project_id(1),
            label: label_id(1),
            name: edit(title("Urgent"), title("Now")),
        }),
        rule(Role::Editor, |_| Action::RemoveLabel {
            project: project_id(1),
            label: label_id(1),
        }),
        rule(Role::Editor, |_| Action::MoveCard {
            task: task_id(1),
            placement: edit(Placement::default(), in_column(1, "a")),
            moved_at: at(NOON),
        }),
        rule(Role::Editor, |_| Action::SetLabel {
            task: task_id(1),
            label: label_id(1),
            on: true,
        }),
        rule(Role::Editor, |_| Action::SetAssignee {
            task: task_id(1),
            user: user(OWNER),
            assigned: true,
        }),
        rule(Role::Editor, |_| Action::DeleteTask { task: task_id(1) }),
        rule(Role::Editor, |_| Action::RestoreTask { task: task_id(1) }),
        rule(Role::Editor, |_| Action::MoveTask {
            task: task_id(1),
            project: edit(project_id(1), project_id(2)),
        }),
        rule(Role::Editor, |actor| Action::Undo {
            action: action_id(100 + actor),
        }),
    ]
}

const ACTIONS_THAT_NEED_A_ROLE: usize = 37;

fn number_among_actions_that_need_a_role(action: &Action) -> Option<usize> {
    Some(match action {
        Action::CreateProject { .. } => return None,
        Action::RenameProject { .. } => 0,
        Action::ArchiveProject { .. } => 1,
        Action::SetMember { .. } => 2,
        Action::RemoveMember { .. } => 3,
        Action::CreateTask { .. } => 4,
        Action::SetTitle { .. } => 5,
        Action::SetDue { .. } => 6,
        Action::SetRepeat { .. } => 7,
        Action::SetPriority { .. } => 8,
        Action::CompleteTask { .. } => 9,
        Action::ReopenTask { .. } => 10,
        Action::AddChecklistItem { .. } => 11,
        Action::RenameChecklistItem { .. } => 12,
        Action::SetChecklistItemDone { .. } => 13,
        Action::RemoveChecklistItem { .. } => 14,
        Action::Undo { .. } => 15,
        Action::EditNotes { .. } => 16,
        Action::ResolveNotes { .. } => 17,
        Action::DeleteTask { .. } => 18,
        Action::RestoreTask { .. } => 19,
        Action::MoveTask { .. } => 20,
        Action::AddColumn { .. } => 21,
        Action::RenameColumn { .. } => 22,
        Action::MoveColumn { .. } => 23,
        Action::RemoveColumn { .. } => 24,
        Action::AddLabel { .. } => 25,
        Action::RenameLabel { .. } => 26,
        Action::RemoveLabel { .. } => 27,
        Action::MoveCard { .. } => 28,
        Action::SetLabel { .. } => 29,
        Action::SetAssignee { .. } => 30,
        Action::SetDoneColumn { .. } => 31,
        Action::SetReminder { .. } => 32,
        Action::SetUnassignedReminders { .. } => 33,
        Action::SetWholeDayReminderTime { .. } => 34,
        Action::MoveChecklistItem { .. } => 35,
        Action::SetTurns { .. } => 36,
    })
}

#[test]
fn the_permission_table_covers_every_action() {
    let covered: BTreeSet<_> = rules()
        .iter()
        .filter_map(|rule| number_among_actions_that_need_a_role(&(rule.action)(OWNER)))
        .collect();
    assert_eq!(covered, (0..ACTIONS_THAT_NEED_A_ROLE).collect());
}

#[test]
fn every_action_is_allowed_from_its_lowest_role_and_up() {
    let members = [
        (OWNER, Role::Owner),
        (EDITOR, Role::Editor),
        (VIEWER, Role::Viewer),
    ];
    for rule in rules() {
        for (actor, role) in members {
            let action = (rule.action)(actor);
            let result = shared_project().apply(submission(500, user(actor), action.clone()));
            if role >= rule.lowest_role {
                assert!(result.is_ok(), "{role:?} {action:?}: {result:?}");
            } else {
                assert_eq!(result, Err(Refusal::NotAllowed), "{role:?} {action:?}");
            }
        }
    }
}

#[test]
fn someone_without_access_gets_the_same_answer_as_for_something_that_does_not_exist() {
    for rule in rules() {
        for outsider in [FORMER_MEMBER, STRANGER] {
            let action = (rule.action)(outsider);
            let attempt = || submission(500, user(outsider), action.clone());
            let hidden = shared_project().apply(attempt());
            let missing = State::default().apply(attempt());
            if outsider == FORMER_MEMBER && matches!(action, Action::Undo { .. }) {
                assert_eq!(hidden, Err(Refusal::NotFound));
            } else {
                assert!(hidden.is_err(), "{action:?}");
                assert_eq!(hidden, missing, "{action:?}");
            }
        }
    }
}

#[test]
fn a_new_project_is_private_to_the_person_who_made_it() {
    let mut state = State::default();
    let create = Action::CreateProject {
        project: project_id(9),
        name: title("Surprise party"),
    };
    act(&mut state, 1, user(OWNER), create);
    let task = Action::CreateTask {
        project: project_id(9),
        task: task_id(9),
        title: title("Order cake"),
    };
    act(&mut state, 2, user(OWNER), task);

    let owner = state.viewed_by(user(OWNER));
    assert_eq!(
        owner.project(project_id(9)).unwrap().role_of(user(OWNER)),
        Some(Role::Owner)
    );
    assert_eq!(owner.tasks().count(), 1);
    assert_eq!(owner.history(task_id(9)).count(), 1);

    let other = state.viewed_by(user(EDITOR));
    assert_eq!(other.projects().count(), 0);
    assert_eq!(other.project(project_id(9)), None);
    assert_eq!(other.tasks().count(), 0);
    assert_eq!(other.task(task_id(9)), None);
    assert_eq!(other.history(task_id(9)).count(), 0);
}

#[test]
fn a_viewer_can_read_and_a_removed_member_cannot() {
    let state = shared_project();
    assert!(state.viewed_by(user(VIEWER)).task(task_id(1)).is_some());
    assert!(
        state
            .viewed_by(user(FORMER_MEMBER))
            .task(task_id(1))
            .is_none()
    );
    assert!(
        state
            .viewed_by(user(FORMER_MEMBER))
            .project(project_id(1))
            .is_none()
    );
}

#[test]
fn a_project_always_keeps_an_owner() {
    let mut state = State::default();
    let create = Action::CreateProject {
        project: project_id(1),
        name: title("Home"),
    };
    act(&mut state, 1, user(OWNER), create);
    act(&mut state, 2, user(OWNER), set_member(EDITOR, Role::Editor));
    let leave = Action::RemoveMember {
        project: project_id(1),
        user: user(OWNER),
    };
    let step_down = set_member(OWNER, Role::Editor);
    assert_eq!(
        state.apply(submission(3, user(OWNER), leave.clone())),
        Err(Refusal::LastOwner)
    );
    assert_eq!(
        state.apply(submission(4, user(OWNER), step_down)),
        Err(Refusal::LastOwner)
    );
    act(&mut state, 5, user(OWNER), set_member(EDITOR, Role::Owner));
    act(&mut state, 6, user(OWNER), leave);
    assert_eq!(state.viewed_by(user(OWNER)).projects().count(), 0);
}

#[test]
fn undo_does_not_change_who_has_access() {
    let mut state = shared_project();
    act(
        &mut state,
        500,
        user(OWNER),
        set_member(STRANGER, Role::Viewer),
    );
    let undo = Action::Undo {
        action: action_id(500),
    };
    assert_eq!(
        state.apply(submission(501, user(OWNER), undo)),
        Err(Refusal::NothingToUndo)
    );
}

#[test]
fn history_never_shows_a_visit_to_a_project_you_cannot_see() {
    let mut state = home();
    let move_to = |from: u128, to: u128| Action::MoveTask {
        task: task_id(1),
        project: Edit {
            seen: project_id(from),
            to: project_id(to),
        },
    };
    let rename = |seen: &str, to: &str| Action::SetTitle {
        task: task_id(1),
        title: Edit {
            seen: title(seen),
            to: title(to),
        },
    };
    let actions = [
        Action::CreateProject {
            project: project_id(2),
            name: title("Surprise"),
        },
        Action::CreateTask {
            project: project_id(1),
            task: task_id(1),
            title: title("Cake"),
        },
        move_to(1, 2),
        rename("Cake", "Secret cake"),
        rename("Secret cake", "Cake"),
        move_to(2, 1),
        rename("Cake", "Big cake"),
    ];
    for (id, action) in (1..).zip(actions) {
        submit(&mut state, id, action).unwrap();
    }
    let seen = |user| -> Vec<_> {
        let history = state.viewed_by(user).history(task_id(1));
        history.map(|entry| entry.submission.id).collect()
    };
    assert_eq!(seen(partner()), [action_id(2), action_id(7)]);
    assert_eq!(seen(allan()), (2..=7).map(action_id).collect::<Vec<_>>());
}
