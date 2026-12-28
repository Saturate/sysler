#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

#[test]
fn the_saved_description_that_the_app_is_built_from_is_current() {
    let saved = include_str!("../openapi.json");
    assert!(
        saved == server::api_description().unwrap(),
        "run `cargo run -p server openapi > crates/server/openapi.json`"
    );
}
