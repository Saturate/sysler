use serde_json::{Value, json};

use super::*;

pub const GARDEN: u128 = 0x101;
pub const SOIL: u128 = 0x201;
pub const BATHROOM: u128 = 0x202;

pub fn every_kind_of_action() -> Vec<Value> {
    let task = uuid(PLANTS);
    let item = uuid(0x500);
    vec![
        create_project(HOME, "Home"),
        create_project(GARDEN, "Garden"),
        json!({"type": "rename_project", "project": uuid(HOME), "name": {"seen": "Home", "to": "House"}}),
        json!({"type": "archive_project", "project": uuid(GARDEN), "archived": true}),
        share(HOME, PARTNER, "editor"),
        share(HOME, STRANGER, "viewer"),
        json!({"type": "remove_member", "project": uuid(HOME), "user": uuid(STRANGER)}),
        create_task(HOME, PLANTS, "Water plants"),
        create_task(HOME, SOIL, "Buy soil"),
        rename(PLANTS, "Water plants", "Water cactus"),
        json!({"type": "set_priority", "task": task, "priority": {"seen": "normal", "to": "high"}}),
        json!({"type": "edit_notes", "task": task, "based_on": uuid(8), "text": "Twice a week"}),
        json!({"type": "edit_notes", "task": task, "based_on": uuid(8), "text": "Not too much"}),
        json!({"type": "resolve_notes", "task": task, "resolves": [uuid(12), uuid(13)], "text": "Both"}),
        json!({"type": "add_checklist_item", "task": task, "item": item, "text": "Fill can"}),
        json!({"type": "rename_checklist_item", "task": task, "item": item, "text": {"seen": "Fill can", "to": "Fill the can"}}),
        json!({"type": "set_checklist_item_done", "task": task, "item": item, "done": true}),
        set_due(PLANTS, "2026-12-01"),
        repeat_daily(PLANTS),
        complete(PLANTS),
        json!({"type": "undo", "action": uuid(20)}),
        complete(PLANTS),
        json!({"type": "reopen_task", "task": task}),
        json!({"type": "remove_checklist_item", "task": task, "item": item}),
        json!({"type": "delete_task", "task": uuid(SOIL)}),
        json!({"type": "restore_task", "task": uuid(SOIL)}),
        json!({"type": "move_task", "task": uuid(SOIL), "project": {"seen": uuid(HOME), "to": uuid(GARDEN)}}),
        json!({"type": "undo", "action": uuid(27)}),
        json!({"type": "undo", "action": uuid(9)}),
        complete(PLANTS),
        json!({"type": "add_column", "project": uuid(HOME), "column": uuid(0x600), "name": "To do", "rank": "a"}),
        json!({"type": "add_column", "project": uuid(HOME), "column": uuid(0x601), "name": "Doing", "rank": "m"}),
        json!({"type": "rename_column", "project": uuid(HOME), "column": uuid(0x600), "name": {"seen": "To do", "to": "Soon"}}),
        json!({"type": "move_column", "project": uuid(HOME), "column": uuid(0x600), "rank": {"seen": "a", "to": "z"}}),
        json!({"type": "add_label", "project": uuid(HOME), "label": uuid(0x700), "name": "Urgent"}),
        json!({"type": "rename_label", "project": uuid(HOME), "label": uuid(0x700), "name": {"seen": "Urgent", "to": "Now"}}),
        json!({"type": "move_card", "task": task, "placement": {"seen": {"column": null, "rank": ""}, "to": {"column": uuid(0x601), "rank": "c"}}, "moved_at": "2026-12-01T12:00:00Z"}),
        json!({"type": "set_label", "task": task, "label": uuid(0x700), "on": true}),
        json!({"type": "set_assignee", "task": task, "user": uuid(ALLAN), "assigned": true}),
        move_task(PLANTS, HOME, GARDEN),
        json!({"type": "undo", "action": uuid(40)}),
        json!({"type": "set_done_column", "project": uuid(HOME), "column": {"seen": null, "to": uuid(0x600)}}),
        json!({"type": "remove_column", "project": uuid(HOME), "column": uuid(0x600)}),
        json!({"type": "remove_label", "project": uuid(HOME), "label": uuid(0x700)}),
        json!({"type": "set_reminder", "task": task, "reminder": {"seen": null, "to": {"minutes_before": 30, "nag_every_minutes": 10}}}),
        json!({"type": "set_unassigned_reminders", "project": uuid(HOME), "remind": {"seen": "everyone", "to": "whoever_set_it"}}),
        json!({"type": "set_whole_day_reminder_time", "project": uuid(HOME), "time": {"seen": "09:00:00", "to": "17:00:00"}}),
        json!({"type": "add_checklist_item", "task": task, "item": uuid(0x501), "text": "Fill can"}),
        json!({"type": "add_checklist_item", "task": task, "item": uuid(0x502), "text": "Find can"}),
        json!({"type": "move_checklist_item", "task": task, "item": uuid(0x502), "after": null}),
        create_task(HOME, BATHROOM, "Clean the bathroom"),
        set_due(BATHROOM, "2026-12-01"),
        repeat_daily(BATHROOM),
        json!({"type": "set_turns", "task": uuid(BATHROOM), "turns": {"seen": null, "to": {"order": [uuid(ALLAN), uuid(PARTNER)], "now": uuid(PARTNER)}}}),
        complete(BATHROOM),
    ]
}
