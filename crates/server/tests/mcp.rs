#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use std::collections::BTreeSet;

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use common::{
    actions::{GARDEN, every_kind_of_action},
    calendar_host::{FAMILY, WORK, calendar_file, with_calendars, with_files},
    issuer::AUDIENCE,
    logs::everything_logged,
    *,
};
use serde_json::{Value, json};
use server::{KeyRefresh, McpUrl, SignIn, TrustedIssuer};
use sqlx::PgPool;

const URGENT: u128 = 0x700;
const DOING: u128 = 0x601;

fn mcp_token(api: &Api, user: u128, scope: &str) -> String {
    let mut claims = api.issuer.claims(&uuid(user));
    claims["aud"] = json!(["https://claude.example.test/client", MCP_URL]);
    claims["scope"] = json!(scope);
    api.issuer.token(&claims)
}

async fn rpc(api: &Api, token: Option<&str>, method: &str, params: Value) -> Reply {
    let mut request = Request::post("/mcp")
        .header("host", "localhost:8080")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18");
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    api.send(request.body(Body::from(body.to_string())).unwrap())
        .await
}

async fn call_with(api: &Api, token: &str, tool: &str, arguments: Value) -> Value {
    let params = json!({"name": tool, "arguments": arguments});
    let reply = rpc(api, Some(token), "tools/call", params).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body
}

async fn call(api: &Api, user: u128, tool: &str, arguments: Value) -> Value {
    let token = mcp_token(
        api,
        user,
        "sysler:read sysler:write sysler:share sysler:calendar",
    );
    call_with(api, &token, tool, arguments).await
}

async fn must_call(api: &Api, user: u128, tool: &str, arguments: Value) -> Value {
    let reply = call(api, user, tool, arguments).await;
    assert!(is_success(&reply), "{tool}: {reply}");
    reply["result"]["structuredContent"].clone()
}

fn is_success(reply: &Value) -> bool {
    reply["result"].is_object() && reply["result"]["isError"] != true
}

fn complaint(reply: &Value) -> &str {
    assert_eq!(reply["result"]["isError"], true, "{reply}");
    reply["result"]["content"][0]["text"].as_str().unwrap()
}

async fn filled_home(pool: PgPool) -> Api {
    let api = shared_home(pool).await;
    let label = json!({"type": "add_label", "project": uuid(HOME), "label": uuid(URGENT), "name": "Urgent"});
    let column = json!({"type": "add_column", "project": uuid(HOME), "column": uuid(DOING), "name": "Doing", "rank": "m"});
    for (id, action) in (50..).zip([
        label,
        column,
        create_project(GARDEN, "Surprise"),
        share(HOME, EDITOR, "editor"),
        share(HOME, VIEWER, "viewer"),
        json!({"type": "add_checklist_item", "task": uuid(PLANTS), "item": uuid(0x500), "text": "Fill can"}),
        json!({"type": "add_checklist_item", "task": uuid(PLANTS), "item": uuid(0x501), "text": "Find can"}),
    ]) {
        api.must(ALLAN, id, action).await;
    }
    api
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn claude_creates_lists_and_completes_a_task(pool: PgPool) {
    let api = filled_home(pool).await;
    let created = must_call(
        &api,
        ALLAN,
        "create_task",
        json!({
            "project": uuid(HOME), "title": "Change filter", "notes": "Under the sink",
            "due": {"date": "2027-01-31", "time": "08:00", "zone": "Europe/Copenhagen"},
            "repeat": {"every": 3, "unit": "months", "after_completion": true},
            "priority": "high", "labels": [uuid(URGENT)], "assignees": [uuid(PARTNER)],
            "checklist": ["Buy filter", "Turn off the water"],
        }),
    )
    .await;
    let task = &created["task"];
    assert_eq!(task["project_name"], "Home");
    assert_eq!(task["label_names"], json!(["Urgent"]));
    assert_eq!(task["assignee_names"], json!(["No name yet (0000)"]));
    assert_eq!(task["checklist"].as_array().unwrap().len(), 2);
    assert_eq!(task["notes"]["current"]["text"], "Under the sink");
    assert_eq!(task["repeat"]["rule"]["from"], "completion");

    let due = must_call(
        &api,
        PARTNER,
        "list_tasks",
        json!({"due_by": "2027-02-01", "assigned_to_me": true}),
    )
    .await;
    assert_eq!(due["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(due["tasks"][0]["title"], "Change filter");

    let done = must_call(&api, PARTNER, "complete_task", json!({"task": task["id"]})).await;
    assert_eq!(done["task"]["status"]["state"], "done");
    let open = must_call(&api, ALLAN, "search_tasks", json!({"text": "filter"})).await;
    let states: Vec<_> = open["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|task| &task["status"]["state"])
        .collect();
    assert_eq!(states, ["open", "done"]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_board_started_from_claude_is_private_and_moving_to_its_last_column_completes(
    pool: PgPool,
) {
    let api = Api::new(pool).await;
    let board = json!({
        "name": "Work", "columns": ["To do", "Doing", "Done"],
        "last_column_means_done": true, "labels": ["Client"],
    });
    let created = must_call(&api, ALLAN, "create_project", board).await;
    let project = &created["project"];
    let columns = project["columns"].as_array().unwrap();
    let names: Vec<_> = columns.iter().map(|column| &column["name"]).collect();
    assert_eq!(names, ["To do", "Doing", "Done"]);
    assert_eq!(project["your_role"], "owner");
    assert_eq!(project["labels"][0]["name"], "Client");

    let task = json!({"project": project["id"], "title": "Send invoice"});
    let task = must_call(&api, ALLAN, "create_task", task).await["task"]["id"].clone();
    let to_done = json!({"task": task, "column": columns[2]["id"]});
    let moved = must_call(&api, ALLAN, "move_task", to_done).await;
    assert_eq!(moved["task"]["status"]["state"], "done");
    let others = must_call(&api, PARTNER, "list_projects", json!({})).await;
    assert_eq!(others["projects"], json!([]));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn one_call_cannot_make_a_huge_change(pool: PgPool) {
    let api = filled_home(pool).await;
    let before = api.tasks(ALLAN, HOME).await;
    let steps = vec!["Step"; 200];
    let many = json!({"project": uuid(HOME), "title": "Endless", "checklist": steps});
    assert!(complaint(&call(&api, ALLAN, "create_task", many).await).contains("too many"));

    let token = mcp_token(&api, ALLAN, "sysler:read sysler:write");
    let long = json!({"name": "search_tasks", "arguments": {"text": "a".repeat(1_100_000)}});
    let reply = rpc(&api, Some(&token), "tools/call", long).await;
    assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(api.tasks(ALLAN, HOME).await, before);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_create_that_fails_halfway_leaves_nothing_behind(pool: PgPool) {
    let api = filled_home(pool).await;
    let before = api.tasks(ALLAN, HOME).await;
    for bad in [
        json!({"labels": [uuid(0xdead)]}),
        json!({"assignees": [uuid(OUTSIDER)]}),
        json!({"repeat": {"every": 1, "unit": "days"}}),
    ] {
        let mut arguments = json!({"project": uuid(HOME), "title": "Half a task"});
        for (name, value) in bad.as_object().unwrap() {
            arguments[name] = value.clone();
        }
        complaint(&call(&api, ALLAN, "create_task", arguments).await);
    }
    assert_eq!(api.tasks(ALLAN, HOME).await, before);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn undoing_a_change_takes_all_its_parts_back(pool: PgPool) {
    let api = filled_home(pool).await;
    let before = api.tasks(ALLAN, HOME).await;
    let created = must_call(
        &api,
        ALLAN,
        "create_task",
        json!({
            "project": uuid(HOME), "title": "Mistake", "notes": "Oops", "priority": "normal",
            "due": {"date": "2027-01-31", "zone": "Europe/Copenhagen"},
            "repeat": {"every": 1, "unit": "months", "last_day_of_month": true},
        }),
    )
    .await;
    must_call(&api, ALLAN, "undo", json!({"actions": created["actions"]})).await;
    assert_eq!(api.tasks(ALLAN, HOME).await, before);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn changing_the_date_of_a_repeating_task_must_say_what_it_applies_to(pool: PgPool) {
    let api = filled_home(pool).await;
    let task = uuid(PLANTS);
    let on = |date: &str| json!({"date": date, "zone": "Europe/Copenhagen"});
    let start = json!({"task": task, "due": on("2027-01-04"), "repeat": {"every": 1, "unit": "weeks", "weekdays": ["monday"]}});
    must_call(&api, ALLAN, "update_task", start).await;

    let unclear = call(
        &api,
        ALLAN,
        "update_task",
        json!({"task": task, "due": on("2027-01-05")}),
    )
    .await;
    assert!(complaint(&unclear).contains("whole_series"));
    let once = json!({"task": task, "due": on("2027-01-05"), "applies_to": "this_occurrence"});
    let moved = must_call(&api, ALLAN, "update_task", once).await;
    assert_eq!(moved["task"]["due"]["date"], "2027-01-05");
    assert_eq!(
        moved["task"]["repeat"]["rule"]["cadence"]["days"],
        json!(["monday"])
    );

    let stop =
        json!({"task": task, "stop_repeating": true, "remove_due": true, "title": "Water once"});
    let stopped = must_call(&api, ALLAN, "update_task", stop).await["task"].clone();
    assert_eq!(
        (&stopped["due"], &stopped["repeat"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(stopped["title"], "Water once");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn reminders_can_be_set_changed_and_found_from_claude(pool: PgPool) {
    let api = filled_home(pool).await;
    let created = must_call(
        &api,
        ALLAN,
        "create_task",
        json!({
            "project": uuid(HOME), "title": "Bins",
            "due": {"date": "2027-01-31", "time": "08:00", "zone": "Europe/Copenhagen"},
            "reminder": {"minutes_before": 30, "nag_every_minutes": 15},
        }),
    )
    .await;
    let task = &created["task"];
    assert_eq!(
        task["reminder"],
        json!({"minutes_before": 30, "nag_every_minutes": 15})
    );
    let once = json!({"task": task["id"], "reminder": {"minutes_before": 60}});
    let changed = must_call(&api, ALLAN, "update_task", once).await;
    assert_eq!(changed["task"]["reminder"]["minutes_before"], 60);
    assert_eq!(changed["conflicts"], json!([]));
    let off = json!({"task": task["id"], "remove_reminder": true});
    let off = must_call(&api, ALLAN, "update_task", off).await;
    assert_eq!(off["task"]["reminder"], Value::Null);
    let undated =
        json!({"project": uuid(HOME), "title": "Someday", "reminder": {"minutes_before": 0}});
    let refused = call(&api, ALLAN, "create_task", undated).await;
    assert_eq!(complaint(&refused), "a reminder needs a due date");

    let channel = must_call(&api, ALLAN, "get_reminder_channel", json!({})).await;
    assert_eq!(channel, api.get(ALLAN, "/v1/me/reminders").await.body);
    assert_eq!(channel["ntfy"]["server"], NTFY_URL);
    assert_eq!(channel["ntfy"]["on"], true);
    let off = json!({"ntfy": false});
    let changed = must_call(&api, ALLAN, "set_reminder_channel", off).await;
    assert_eq!(changed["ntfy"]["on"], false);
    assert_eq!(changed, api.get(ALLAN, "/v1/me/reminders").await.body);
    let theirs = api.get(PARTNER, "/v1/me/reminders").await.body;
    assert_eq!(theirs["ntfy"]["on"], true);
}

fn every_change() -> Vec<(&'static str, Value)> {
    let task = uuid(PLANTS);
    vec![
        (
            "create_task",
            json!({"project": uuid(HOME), "title": "New"}),
        ),
        (
            "update_task",
            json!({
                "task": task, "title": "Water cactus", "repeat": {"every": 1, "unit": "weeks"},
                "due": {"date": "2027-01-31", "zone": "Europe/Copenhagen"},
            }),
        ),
        (
            "set_label",
            json!({"task": task, "label": uuid(URGENT), "on": true}),
        ),
        (
            "add_column",
            json!({"project": uuid(HOME), "name": "Waiting"}),
        ),
        (
            "update_column",
            json!({"project": uuid(HOME), "column": uuid(DOING), "name": "Busy"}),
        ),
        ("add_label", json!({"project": uuid(HOME), "name": "Soon"})),
        (
            "rename_label",
            json!({"project": uuid(HOME), "label": uuid(URGENT), "name": "Now"}),
        ),
        (
            "rename_checklist_item",
            json!({"task": task, "item": uuid(0x500), "text": "Fill the can"}),
        ),
        ("merge_notes", json!({"task": task, "text": "Not too much"})),
        (
            "set_assignee",
            json!({"task": task, "person": uuid(EDITOR), "assigned": true}),
        ),
        (
            "set_turns",
            json!({"task": task, "people": [uuid(ALLAN), uuid(EDITOR)], "now": uuid(ALLAN)}),
        ),
        (
            "add_checklist_item",
            json!({"task": task, "text": "Dry hands"}),
        ),
        (
            "set_checklist_item_done",
            json!({"task": task, "item": uuid(0x500), "done": true}),
        ),
        (
            "move_checklist_item",
            json!({"task": task, "item": uuid(0x501)}),
        ),
        ("move_task", json!({"task": task, "column": uuid(DOING)})),
        (
            "remove_checklist_item",
            json!({"task": task, "item": uuid(0x500)}),
        ),
        (
            "remove_column",
            json!({"project": uuid(HOME), "column": uuid(DOING)}),
        ),
        (
            "remove_label",
            json!({"project": uuid(HOME), "label": uuid(URGENT)}),
        ),
        ("complete_task", json!({"task": task})),
        ("reopen_task", json!({"task": task})),
        ("delete_task", json!({"task": task})),
        ("restore_task", json!({"task": task})),
    ]
}

fn every_change_for_owners() -> Vec<(&'static str, Value)> {
    vec![
        (
            "update_project",
            json!({"project": uuid(HOME), "name": "House"}),
        ),
        (
            "share_project",
            json!({"project": uuid(HOME), "person": uuid(STRANGER), "role": "viewer"}),
        ),
        (
            "remove_member",
            json!({"project": uuid(HOME), "person": uuid(STRANGER)}),
        ),
    ]
}

fn every_calendar_tool() -> Vec<(&'static str, Value)> {
    let link = "https://calendar.example.test/new.ics";
    vec![
        ("list_calendars", json!({})),
        (
            "list_events",
            json!({"from": "2027-01-01", "to": "2027-01-31", "zone": "Europe/Copenhagen"}),
        ),
        ("add_calendar", json!({"name": "New", "link": link})),
        (
            "update_calendar",
            json!({"calendar": uuid(WORK), "name": "Job"}),
        ),
        ("remove_calendar", json!({"calendar": uuid(WORK)})),
    ]
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn only_owners_can_share_or_rename_a_project_from_claude(pool: PgPool) {
    let api = filled_home(pool).await;
    let path = format!("/v1/projects/{}/sync", uuid(HOME));
    for (tool, arguments) in every_change_for_owners() {
        let before = api.get(ALLAN, &path).await.body;
        let hidden = call(&api, OUTSIDER, tool, arguments.clone()).await;
        assert_eq!(complaint(&hidden), "not found", "{tool}");
        for member in [VIEWER, EDITOR] {
            let refused = call(&api, member, tool, arguments.clone()).await;
            assert!(complaint(&refused).contains("your role"), "{tool}");
        }
        assert_eq!(api.get(ALLAN, &path).await.body, before, "{tool}");
        must_call(&api, ALLAN, tool, arguments).await;
        assert_ne!(api.get(ALLAN, &path).await.body, before, "{tool}");
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn sharing_needs_its_own_permission_from_claude_and_over_rest(pool: PgPool) {
    let api = filled_home(pool).await;
    let with_person = json!({"project": uuid(HOME), "person": uuid(STRANGER), "role": "editor"});
    let write = mcp_token(&api, ALLAN, "sysler:read sysler:write");
    let sharing = [
        ("share_project", with_person.clone()),
        (
            "remove_member",
            json!({"project": uuid(HOME), "person": uuid(PARTNER)}),
        ),
        ("list_people", json!({})),
    ];
    for (tool, arguments) in sharing {
        let refused = call_with(&api, &write, tool, arguments).await;
        assert!(complaint(&refused).contains("sysler:share"), "{tool}");
    }
    let share_only = mcp_token(&api, ALLAN, "sysler:read sysler:share");
    let shared = call_with(&api, &share_only, "share_project", with_person).await;
    assert!(is_success(&shared), "{shared}");
    let new = json!({"project": uuid(HOME), "title": "New"});
    let refused = call_with(&api, &share_only, "create_task", new).await;
    assert!(complaint(&refused).contains("sysler:write"));

    let mut claims = api.issuer.claims(&uuid(ALLAN));
    let mut rest = |scope: &str| {
        claims["scope"] = json!(scope);
        api.issuer.token(&claims)
    };
    let (write, share_only) = (rest("sysler:write"), rest("sysler:share"));
    let sharing = share(HOME, OUTSIDER, "viewer");
    let writing = create_task(HOME, 0x900, "New");
    for (id, token, action, expected) in [
        (900, &write, &sharing, StatusCode::FORBIDDEN),
        (901, &share_only, &writing, StatusCode::FORBIDDEN),
        (902, &write, &writing, StatusCode::OK),
        (903, &share_only, &sharing, StatusCode::OK),
    ] {
        let reply = api.act_with(token, id, action.clone()).await;
        assert_eq!(reply.status, expected, "{id}: {}", reply.body);
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn claude_has_a_tool_for_every_kind_of_action(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    let new = json!({"name": "Home", "columns": ["To do", "Done"], "last_column_means_done": true, "labels": ["Urgent"]});
    let project = must_call(&api, ALLAN, "create_project", new).await["project"].clone();
    let (home, column, label) = (
        &project["id"],
        &project["columns"][0]["id"],
        &project["labels"][0]["id"],
    );
    let garden =
        must_call(&api, ALLAN, "create_project", json!({"name": "Garden"})).await["project"]["id"]
            .clone();
    let due = json!({"date": "2027-01-31", "zone": "Europe/Copenhagen"});
    let new = json!({
        "project": home, "title": "Bins", "notes": "Both", "priority": "high", "due": due,
        "repeat": {"every": 1, "unit": "weeks"}, "reminder": {"minutes_before": 0},
        "labels": [label], "assignees": [uuid(ALLAN)], "checklist": ["Paper"],
    });
    let task = must_call(&api, ALLAN, "create_task", new).await["task"].clone();
    let (id, item) = (&task["id"], &task["checklist"][0]["id"]);
    for (tool, arguments) in [
        (
            "update_task",
            json!({"task": id, "title": "Take out the bins"}),
        ),
        (
            "rename_checklist_item",
            json!({"task": id, "item": item, "text": "Glass"}),
        ),
        (
            "set_checklist_item_done",
            json!({"task": id, "item": item, "done": true}),
        ),
        ("move_checklist_item", json!({"task": id, "item": item})),
        ("remove_checklist_item", json!({"task": id, "item": item})),
        ("merge_notes", json!({"task": id, "text": "Every week"})),
        ("move_task", json!({"task": id, "column": column})),
        ("set_turns", json!({"task": id, "people": []})),
        ("move_task", json!({"task": id, "project": garden})),
        ("complete_task", json!({"task": id})),
        ("reopen_task", json!({"task": id})),
        ("delete_task", json!({"task": id})),
        ("restore_task", json!({"task": id})),
        (
            "undo",
            json!({"actions": task["notes"]["current"]["written_by"]}),
        ),
        (
            "share_project",
            json!({"project": home, "person": uuid(PARTNER), "role": "editor"}),
        ),
        (
            "remove_member",
            json!({"project": home, "person": uuid(PARTNER)}),
        ),
        (
            "update_column",
            json!({"project": home, "column": column, "name": "Soon", "after": project["columns"][1]["id"]}),
        ),
        ("remove_column", json!({"project": home, "column": column})),
        (
            "rename_label",
            json!({"project": home, "label": label, "name": "Now"}),
        ),
        ("remove_label", json!({"project": home, "label": label})),
        (
            "update_project",
            json!({"project": home, "name": "House", "archived": true, "remind_when_unassigned": "nobody", "remind_whole_day_tasks_at": "17:00"}),
        ),
    ] {
        let reply = call(&api, ALLAN, tool, arguments).await;
        assert!(is_success(&reply) || tool == "undo", "{tool}: {reply}");
    }
    let new = json!({"project": garden, "title": "Mistake"});
    let mistake = must_call(&api, ALLAN, "create_task", new).await;
    must_call(&api, ALLAN, "undo", json!({"actions": mistake["actions"]})).await;

    let used: BTreeSet<String> =
        sqlx::query_scalar("SELECT DISTINCT submission -> 'action' ->> 'type' FROM actions")
            .fetch_all(&pool)
            .await
            .unwrap()
            .into_iter()
            .collect();
    let every_kind: BTreeSet<String> = every_kind_of_action()
        .iter()
        .map(|action| action["type"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(used, every_kind);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn claude_puts_a_step_first_or_right_after_another(pool: PgPool) {
    let api = Api::new(pool).await;
    let project = must_call(&api, ALLAN, "create_project", json!({"name": "Home"})).await;
    let new = json!({"project": project["project"]["id"], "title": "Filter", "checklist": ["Unplug", "Rinse", "Dry"]});
    let task = must_call(&api, ALLAN, "create_task", new).await["task"].clone();
    let step = |n: usize| &task["checklist"][n]["id"];
    for (arguments, expected) in [
        (
            json!({"task": task["id"], "item": step(2)}),
            ["Dry", "Unplug", "Rinse"],
        ),
        (
            json!({"task": task["id"], "item": step(2), "after": step(0)}),
            ["Unplug", "Dry", "Rinse"],
        ),
    ] {
        let moved = must_call(&api, ALLAN, "move_checklist_item", arguments).await;
        let steps = moved["task"]["checklist"].as_array().unwrap();
        let texts: Vec<_> = steps
            .iter()
            .map(|step| step["text"].as_str().unwrap())
            .collect();
        assert_eq!(texts, expected);
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn claude_lets_people_take_turns_and_says_who_is_next(pool: PgPool) {
    let api = filled_home(pool).await;
    let new = json!({
        "project": uuid(HOME), "title": "Clean the bathroom", "assignees": [uuid(EDITOR)],
        "due": {"date": "2027-01-31", "zone": "Europe/Copenhagen"},
        "repeat": {"every": 2, "unit": "weeks"},
    });
    let task = must_call(&api, ALLAN, "create_task", new).await["task"]["id"].clone();
    let people = json!([uuid(ALLAN), uuid(EDITOR)]);

    let alone = json!({"task": task, "people": [uuid(ALLAN)]});
    let alone = call(&api, ALLAN, "set_turns", alone).await;
    assert!(complaint(&alone).contains("at least two people"));
    let looks = json!({"task": task, "people": [uuid(ALLAN), uuid(VIEWER)]});
    let looks = call(&api, ALLAN, "set_turns", looks).await;
    assert!(complaint(&looks).contains("cannot take turns"));

    let start = json!({"task": task, "people": people});
    let started = must_call(&api, ALLAN, "set_turns", start).await["task"].clone();
    assert_eq!(started["repeat"]["turns"]["now"], uuid(EDITOR));
    assert_eq!(
        started["next_turn_name"],
        format!("{}@example.test", uuid(ALLAN))
    );

    let swap = json!({"task": task, "people": people, "now": uuid(ALLAN)});
    let swapped = must_call(&api, ALLAN, "set_turns", swap).await["task"].clone();
    assert_eq!(swapped["assignees"], json!([uuid(ALLAN)]));

    must_call(&api, ALLAN, "complete_task", json!({"task": task})).await;
    let left = json!({"project": uuid(HOME)});
    let left = must_call(&api, ALLAN, "list_tasks", left).await;
    let next = left["tasks"].as_array().unwrap();
    let next = next
        .iter()
        .find(|task| task["title"] == "Clean the bathroom");
    assert_eq!(next.unwrap()["assignees"], json!([uuid(EDITOR)]));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn claude_can_choose_how_a_projects_reminders_work(pool: PgPool) {
    let api = filled_home(pool).await;
    let update = json!({"project": uuid(HOME), "remind_when_unassigned": "whoever_set_it", "remind_whole_day_tasks_at": "17:00"});
    let refused = call(&api, EDITOR, "update_project", update.clone()).await;
    assert!(complaint(&refused).contains("your role"));
    must_call(&api, ALLAN, "update_project", update).await;
    let listed = must_call(&api, EDITOR, "list_projects", json!({})).await;
    let expected = json!({"when_unassigned": "whoever_set_it", "whole_day_tasks_at": "17:00:00"});
    assert_eq!(listed["projects"][0]["reminders"], expected);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn columns_go_where_they_are_put_and_one_can_mean_done(pool: PgPool) {
    let api = Api::new(pool).await;
    let new = json!({"name": "Work", "columns": ["To do", "Done"]});
    let project = must_call(&api, ALLAN, "create_project", new).await["project"].clone();
    let (home, to_do, done) = (
        &project["id"],
        &project["columns"][0]["id"],
        &project["columns"][1]["id"],
    );
    let doing = json!({"project": home, "name": "Doing", "after": to_do});
    must_call(&api, ALLAN, "add_column", doing).await;
    let last = json!({"project": home, "name": "Someday"});
    let project = must_call(&api, ALLAN, "add_column", last).await["project"].clone();
    let someday = &project["columns"][3]["id"];
    let first = json!({"project": home, "column": someday, "first": true});
    must_call(&api, ALLAN, "update_column", first).await;
    let means_done = json!({"project": home, "column": done, "means_done": true});
    let project = must_call(&api, ALLAN, "update_column", means_done).await["project"].clone();
    let columns: Vec<_> = project["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|column| {
            (
                column["name"].as_str().unwrap(),
                column["means_done"] == true,
            )
        })
        .collect();
    assert_eq!(
        columns,
        [
            ("Someday", false),
            ("To do", false),
            ("Doing", false),
            ("Done", true)
        ]
    );
    let after_itself = json!({"project": home, "column": done, "after": done});
    let refused = call(&api, ALLAN, "update_column", after_itself).await;
    assert_eq!(complaint(&refused), "not found");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn the_permission_table_holds_for_every_tool(pool: PgPool) {
    let api = filled_home(pool).await;
    let path = format!("/v1/projects/{}/sync", uuid(HOME));
    let mut last_change = Value::Null;
    for (tool, arguments) in every_change() {
        let before = api.get(ALLAN, &path).await.body;
        let hidden = call(&api, OUTSIDER, tool, arguments.clone()).await;
        assert_eq!(complaint(&hidden), "not found", "{tool}");
        let refused = call(&api, VIEWER, tool, arguments.clone()).await;
        assert!(complaint(&refused).contains("your role"), "{tool}");
        assert_eq!(api.get(ALLAN, &path).await.body, before, "{tool}");
        last_change = must_call(&api, EDITOR, tool, arguments).await["actions"].clone();
        assert_ne!(api.get(ALLAN, &path).await.body, before, "{tool}");
    }
    for other in [OUTSIDER, VIEWER, ALLAN] {
        let undo = call(&api, other, "undo", json!({"actions": last_change})).await;
        assert_eq!(complaint(&undo), "there is nothing to undo");
    }
    must_call(&api, EDITOR, "undo", json!({"actions": last_change})).await;
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn no_tool_reveals_another_persons_private_project(pool: PgPool) {
    let api = filled_home(pool).await;
    api.must(
        ALLAN,
        90,
        create_task(GARDEN, 0x900, "Buy plants for the party"),
    )
    .await;
    for (tool, arguments) in [
        ("list_projects", json!({})),
        ("list_tasks", json!({"include_done": true})),
        ("search_tasks", json!({"text": "plants"})),
    ] {
        let seen = must_call(&api, PARTNER, tool, arguments.clone())
            .await
            .to_string();
        assert!(seen.contains(&uuid(HOME)), "{tool}");
        assert!(
            !seen.contains(&uuid(GARDEN)) && !seen.contains("party"),
            "{tool}: {seen}"
        );
        let nothing = must_call(&api, OUTSIDER, tool, arguments).await.to_string();
        assert!(!nothing.contains(&uuid(HOME)), "{tool}: {nothing}");
    }
    for (tool, hidden, missing) in [
        (
            "get_task",
            json!({"task": uuid(0x900)}),
            json!({"task": uuid(0xdead)}),
        ),
        (
            "list_tasks",
            json!({"project": uuid(GARDEN)}),
            json!({"project": uuid(0xdead)}),
        ),
        (
            "move_task",
            json!({"task": uuid(PLANTS), "project": uuid(GARDEN)}),
            json!({"task": uuid(PLANTS), "project": uuid(0xdead)}),
        ),
    ] {
        let hidden = call(&api, PARTNER, tool, hidden).await;
        assert_eq!(hidden, call(&api, PARTNER, tool, missing).await, "{tool}");
        assert_eq!(complaint(&hidden), "not found");
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn tools_are_marked_so_that_claude_knows_what_to_ask_about(pool: PgPool) {
    let api = Api::new(pool).await;
    let token = mcp_token(&api, ALLAN, "sysler:read");
    let reply = rpc(&api, Some(&token), "tools/list", json!({})).await.body;
    let tools = reply["result"]["tools"].as_array().unwrap().clone();
    let named = |hint: &str| {
        let mut names: Vec<_> = tools
            .iter()
            .filter(|tool| tool["annotations"][hint] == true)
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        names.sort_unstable();
        names
    };
    assert_eq!(
        named("readOnlyHint"),
        [
            "get_reminder_channel",
            "get_task",
            "list_calendars",
            "list_events",
            "list_people",
            "list_projects",
            "list_tasks",
            "search_tasks",
            "show_today"
        ]
    );
    assert_eq!(
        named("destructiveHint"),
        [
            "delete_task",
            "merge_notes",
            "remove_calendar",
            "remove_checklist_item",
            "remove_column",
            "remove_label",
            "remove_member",
            "rename_checklist_item",
            "rename_label",
            "share_project",
            "undo",
            "update_calendar",
            "update_column",
            "update_project",
            "update_task"
        ]
    );
    assert_eq!(
        named("openWorldHint"),
        [
            "add_calendar",
            "list_events",
            "show_today",
            "update_calendar"
        ]
    );
    let mut expected: Vec<_> = every_change().iter().map(|(tool, _)| *tool).collect();
    expected.extend(every_change_for_owners().iter().map(|(tool, _)| *tool));
    expected.extend(every_calendar_tool().iter().map(|(tool, _)| *tool));
    expected.extend([
        "set_reminder_channel",
        "show_today",
        "create_project",
        "get_reminder_channel",
        "get_task",
        "list_people",
        "list_projects",
        "list_tasks",
        "search_tasks",
        "undo",
    ]);
    let mut all: Vec<_> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    all.sort_unstable();
    expected.sort_unstable();
    assert_eq!(all, expected);
    for tool in &tools {
        for hint in ["readOnlyHint", "openWorldHint"] {
            assert!(tool["annotations"][hint].is_boolean(), "{tool}");
        }
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn web_tokens_and_mcp_tokens_do_not_work_in_each_others_place(pool: PgPool) {
    let api = shared_home(pool).await;
    let web = api.token(ALLAN);
    let mcp = mcp_token(&api, ALLAN, "sysler:read sysler:write");
    let refused = rpc(&api, Some(&web), "tools/list", json!({})).await;
    assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        rpc(&api, Some(&mcp), "tools/list", json!({})).await.status,
        StatusCode::OK
    );
    assert_eq!(
        api.get_with(&mcp, "/v1/projects").await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        api.get_with(&web, "/v1/projects").await.status,
        StatusCode::OK
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn without_a_token_claude_is_told_where_to_sign_in(pool: PgPool) {
    let api = Api::new(pool).await;
    for (token, error) in [(None, ""), (Some("a.b.c"), "invalid_token")] {
        let reply = rpc(&api, token, "initialize", json!({})).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        let challenge = reply.headers["www-authenticate"].to_str().unwrap();
        let metadata = "http://localhost:8080/.well-known/oauth-protected-resource/mcp";
        assert!(challenge.starts_with("Bearer "), "{challenge}");
        assert!(
            challenge.contains(&format!(r#"resource_metadata="{metadata}""#)),
            "{challenge}"
        );
        assert!(challenge.contains(error), "{challenge}");
    }
    let request = Request::get("/.well-known/oauth-protected-resource/mcp")
        .body(Body::empty())
        .unwrap();
    let metadata = api.send(request).await.body;
    assert_eq!(metadata["resource"], MCP_URL);
    assert_eq!(metadata["authorization_servers"], json!([api.issuer.url]));
    assert_eq!(
        metadata["scopes_supported"],
        json!([
            "sysler:read",
            "sysler:write",
            "sysler:share",
            "sysler:calendar"
        ])
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_read_only_token_can_read_but_not_change_anything(pool: PgPool) {
    let api = filled_home(pool).await;
    let read = mcp_token(&api, EDITOR, "sysler:read");
    assert!(is_success(
        &call_with(&api, &read, "list_tasks", json!({})).await
    ));
    let mut changes = every_change();
    changes.push(("undo", json!({"actions": [uuid(1)]})));
    changes.push(("create_project", json!({"name": "Work"})));
    changes.push(("set_reminder_channel", json!({"ntfy": false})));
    for (tool, arguments) in changes {
        let refused = call_with(&api, &read, tool, arguments).await;
        assert!(complaint(&refused).contains("sysler:write"), "{tool}");
    }
    let neither = mcp_token(&api, EDITOR, "openid");
    let reply = rpc(&api, Some(&neither), "tools/list", json!({})).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_request_through_another_host_name_is_refused(pool: PgPool) {
    let api = Api::new(pool).await;
    let request = Request::post("/mcp")
        .header("host", "evil.test")
        .header(
            "authorization",
            format!("Bearer {}", mcp_token(&api, ALLAN, "sysler:read")),
        )
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .body(Body::from(
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}).to_string(),
        ))
        .unwrap();
    assert_eq!(api.send(request).await.status, StatusCode::FORBIDDEN);
}

#[test]
fn the_mcp_address_is_exact_and_never_shared_with_the_web() {
    for url in [
        "http://sysler.test/mcp",
        "https://sysler.test/",
        "https://sysler.test/mcp/",
        "https://sysler.test/mcp?a=b",
        "https://sysler.test/x/mcp",
        "mcp",
    ] {
        assert!(McpUrl::new(url).is_err(), "{url}");
    }
    let mcp_url = McpUrl::new("https://sysler.test/mcp").unwrap();
    let shared =
        TrustedIssuer::new("https://id.test/", [AUDIENCE, "https://sysler.test/mcp"]).unwrap();
    assert!(SignIn::new(vec![shared], mcp_url, KeyRefresh::default()).is_err());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn claude_adds_shares_and_removes_a_calendar_without_repeating_its_link(pool: PgPool) {
    let logged = everything_logged();
    let api = shared_home(pool).await;
    let link = "https://calendar.example.test/only-for-claude/calendar.ics";
    let new = json!({"name": "Work", "link": link});
    let added = must_call(&api, ALLAN, "add_calendar", new).await;
    assert_eq!(added["name"], "Work");
    assert_eq!(added["shared"], false);
    let calendar = &added["id"];
    let shown = async |user| {
        let list = must_call(&api, user, "list_calendars", json!({})).await;
        list["calendars"].as_array().unwrap().clone()
    };
    assert_eq!(shown(PARTNER).await, [Value::Null; 0]);
    let update = json!({"calendar": calendar, "link": link, "shared": true, "name": "Job"});
    let updated = must_call(&api, ALLAN, "update_calendar", update).await;
    assert_eq!(updated["name"], "Job");
    assert_eq!(shown(PARTNER).await[0]["name"], "Job");

    let bad = json!({"name": "Work", "link": "http://only-for-claude.example.test/"});
    let refused = call(&api, ALLAN, "add_calendar", bad).await;
    assert!(!is_success(&refused), "{refused}");
    for seen in [added.to_string(), updated.to_string(), refused.to_string()] {
        assert!(!seen.contains("only-for-claude"), "{seen}");
    }
    assert!(!logged.text().contains("only-for-claude"));

    let one = json!({"calendar": calendar});
    let not_theirs = call(&api, PARTNER, "remove_calendar", one.clone()).await;
    assert!(!is_success(&not_theirs));
    must_call(&api, ALLAN, "remove_calendar", one).await;
    assert_eq!(shown(ALLAN).await, [Value::Null; 0]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn claude_shows_today_with_names_and_events(pool: PgPool) {
    let api = with_calendars(pool).await;
    api.must(ALLAN, 50, create_task(HOME, 0x300, "Bins")).await;
    api.must(ALLAN, 51, set_due(0x300, "2027-01-04")).await;
    api.must(ALLAN, 52, set_due(PLANTS, "2027-01-05")).await;
    let day = json!({"zone": "Europe/Copenhagen", "date": "2027-01-05"});
    let today = must_call(&api, ALLAN, "show_today", day.clone()).await;
    assert_eq!(today["date"], "2027-01-05");
    assert_eq!(today["overdue"]["tasks"][0]["title"], "Bins");
    assert_eq!(today["due"]["tasks"][0]["title"], "Water plants");
    assert_eq!(today["due"]["tasks"][0]["project_name"], "Home");
    let events = &today["calendar_events"];
    assert_eq!(events["events"][0]["title"], "Doctor");
    assert_eq!(events["events"][1]["title"], "Standup");
    assert_eq!(events["left_out"], 0);

    let theirs = must_call(&api, PARTNER, "show_today", day.clone()).await;
    assert!(theirs.to_string().contains(&uuid(FAMILY)));
    assert!(!theirs.to_string().contains("Doctor"), "{theirs}");
    assert!(!theirs.to_string().contains("Standup"), "{theirs}");

    let read = mcp_token(&api, ALLAN, "sysler:read");
    let without = call_with(&api, &read, "show_today", day).await;
    let without = &without["result"]["structuredContent"];
    assert_eq!(without["due"]["tasks"][0]["title"], "Water plants");
    assert_eq!(without["calendar_events"], Value::Null);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn calendars_need_their_own_permission_from_claude(pool: PgPool) {
    let api = with_calendars(pool).await;
    let others = mcp_token(&api, ALLAN, "sysler:read sysler:write sysler:share");
    for (tool, arguments) in every_calendar_tool() {
        let refused = call_with(&api, &others, tool, arguments).await;
        assert!(complaint(&refused).contains("sysler:calendar"), "{tool}");
    }
    let calendars = mcp_token(&api, ALLAN, "sysler:read sysler:calendar");
    let share = json!({"calendar": uuid(WORK), "shared": true});
    let refused = call_with(&api, &calendars, "update_calendar", share).await;
    assert!(complaint(&refused).contains("sysler:share"));
    for (tool, arguments) in every_calendar_tool() {
        let reply = call_with(&api, &calendars, tool, arguments).await;
        assert!(is_success(&reply), "{tool}: {reply}");
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn claude_gets_the_first_events_of_a_long_list_and_how_many_are_left_out(pool: PgPool) {
    let daily = calendar_file("Pill").replace("SUMMARY", "RRULE:FREQ=DAILY\r\nSUMMARY");
    let api = with_files(pool, daily, calendar_file("Dinner")).await;
    let year = json!({"from": "2027-01-01", "to": "2027-12-31", "zone": "Europe/Copenhagen"});
    let list = must_call(&api, ALLAN, "list_events", year).await;
    let shown = list["events"].as_array().unwrap().len();
    assert_eq!(shown, 200);
    assert_eq!(list["events"][0]["starts"]["date"], "2027-01-05");
    let (dinner, pills) = (1, 361);
    assert_eq!(list["left_out"], dinner + pills - 200);
}
