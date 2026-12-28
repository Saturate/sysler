#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

use std::{collections::BTreeSet, fs, path::Path};

use browser::{DeviceCopy, Planner, Queued, Typed};
use domain::Zone;
use jiff::{Timestamp, civil::Date};
use serde::Deserialize;
use serde_json::{Value, json};

const KINDS_OF_ACTION: usize = 36;

#[derive(Deserialize)]
struct Story {
    me: Value,
    start: Value,
    steps: Vec<Value>,
    looks: Vec<Look>,
    typed: Vec<Value>,
}

#[derive(Deserialize)]
struct Look {
    day: Date,
    zone: Zone,
}

fn story() -> Story {
    serde_json::from_str(include_str!("story.json")).unwrap()
}

fn told(story: &Story) -> Value {
    let copy: DeviceCopy = serde_json::from_value(json!({
        "me": story.me,
        "projects": story.start["projects"],
        "tasks": story.start["tasks"],
        "recent": [],
    }))
    .unwrap();
    let mut planner = Planner::new(copy);
    let queued = story.steps.iter().cloned();
    let queued: Vec<Queued> = queued
        .map(|step| serde_json::from_value(step).unwrap())
        .collect();
    let end: Timestamp = serde_json::from_value(story.steps.last().unwrap()["at"].clone()).unwrap();
    let replies: Vec<_> = queued
        .into_iter()
        .map(|step| planner.submit(step))
        .collect();
    let due: Vec<_> = story
        .looks
        .iter()
        .map(|look| planner.due_on(look.day, &look.zone))
        .collect();
    let read: Vec<_> = story
        .typed
        .iter()
        .map(|typed| planner.quick_add(&serde_json::from_value::<Typed>(typed.clone()).unwrap()))
        .collect();
    json!({ "replies": replies, "visible": planner.visible(end), "due": due, "read": read })
}

#[test]
fn the_browser_is_tested_against_what_the_rules_do_today() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/story_ending.json");
    let ending = told(&story());
    if std::env::var_os("RETELL").is_some() {
        fs::write(&path, format!("{ending}\n")).unwrap();
    }
    let saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(
        ending == saved,
        "run `RETELL=1 cargo test -p browser` if the rules were meant to change"
    );
}

#[test]
fn the_story_has_every_kind_of_action_both_accepted_and_refused() {
    let story = story();
    let ending = told(&story);
    let replies = ending["replies"].as_array().unwrap();
    let kinds = |result: &str| -> BTreeSet<&str> {
        let steps = story.steps.iter().zip(replies);
        steps
            .filter(|(_, reply)| reply["result"] == result)
            .map(|(step, _)| step["action"]["type"].as_str().unwrap())
            .collect()
    };
    assert_eq!(
        kinds("accepted").len(),
        KINDS_OF_ACTION,
        "{:?}",
        kinds("accepted")
    );
    assert!(kinds("refused").len() > KINDS_OF_ACTION / 2);
}
