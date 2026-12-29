#![allow(clippy::unwrap_used, reason = "a failed setup should fail the test")]

mod common;

use std::time::Duration;

use axum::http::StatusCode;
use common::{Api, issuer::TestIssuer};
use serde_json::{Value, json};
use sqlx::PgPool;

const TINE: &str = "tine";
const WEBP: &[u8] = b"RIFF\x04\x00\x00\x00WEBPVP8 ";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest";
const SVG: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script/></svg>";
const HALF_A_MEGABYTE: usize = 512 * 1024;

fn token(api: &Api, may_see_the_profile: bool) -> String {
    let mut claims = api.issuer.claims(TINE);
    if may_see_the_profile {
        let scope = format!("profile {}", claims["scope"].as_str().unwrap());
        claims["scope"] = json!(scope);
    }
    api.issuer.token(&claims)
}

fn has_picture_at(api: &Api, address: &str) {
    api.issuer.answers_about(
        TINE,
        json!({"sub": TINE, "name": "Tine", "picture": address}),
    );
}

async fn picture_after_asking(api: &Api, token: &str) -> Value {
    let asked = api.issuer.questions_about_people();
    api.get_with(token, "/v1/me").await;
    while api.issuer.questions_about_people() == asked {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    tokio::time::sleep(Duration::from_millis(150)).await;
    api.get_with(token, "/v1/me").await.body["picture"].clone()
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_person_has_the_picture_the_sign_in_server_has(pool: PgPool) {
    let api = Api::new(pool).await;
    has_picture_at(&api, &api.issuer.has_picture("one", WEBP));
    let token = token(&api, true);
    let picture = picture_after_asking(&api, &token).await;
    let path = format!("/v1/pictures/{}", picture.as_str().unwrap());

    let reply = api.get(common::PARTNER, &path).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.headers["content-type"], "image/webp");
    assert_eq!(reply.headers["x-content-type-options"], "nosniff");
    assert!(
        reply.headers["cache-control"]
            .to_str()
            .unwrap()
            .starts_with("private")
    );
    let people = api.get(common::PARTNER, "/v1/people").await.body;
    let tine = people
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["label"] == "Tine");
    assert_eq!(tine.unwrap()["picture"], picture);
    assert_eq!(
        api.get_with("nobody", &path).await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_new_picture_replaces_the_old_one_and_a_removed_one_goes_away(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    has_picture_at(&api, &api.issuer.has_picture("one", WEBP));
    let token = token(&api, true);
    let first = picture_after_asking(&api, &token).await;

    let api = Api::with_issuer(pool.clone(), api.issuer, common::eager());
    assert_eq!(picture_after_asking(&api, &token).await, first);
    assert_eq!(
        api.issuer.picture_requests(),
        1,
        "a known picture is not fetched again"
    );

    let api = Api::with_issuer(pool.clone(), api.issuer, common::eager());
    has_picture_at(&api, &api.issuer.has_picture("two", PNG));
    let second = picture_after_asking(&api, &token).await;
    assert_ne!(second, first);
    let old = format!("/v1/pictures/{}", first.as_str().unwrap());
    assert_eq!(
        api.get_with(&token, &old).await.status,
        StatusCode::NOT_FOUND
    );

    let api = Api::with_issuer(pool, api.issuer, common::eager());
    api.issuer
        .answers_about(TINE, json!({"sub": TINE, "name": "Tine"}));
    assert_eq!(picture_after_asking(&api, &token).await, Value::Null);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_drawing_that_can_hold_scripts_or_a_huge_file_is_refused(pool: PgPool) {
    for unusable in [
        SVG.to_vec(),
        [WEBP, &vec![0; HALF_A_MEGABYTE]].concat(),
        Vec::new(),
    ] {
        let api = Api::with_issuer(pool.clone(), TestIssuer::start().await, common::eager());
        has_picture_at(&api, &api.issuer.has_picture("one", &unusable));
        assert_eq!(
            picture_after_asking(&api, &token(&api, true)).await,
            Value::Null
        );
        assert_eq!(api.issuer.picture_requests(), 1);
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn the_access_token_is_never_sent_to_another_address(pool: PgPool) {
    let (api, elsewhere) = (Api::new(pool).await, TestIssuer::start().await);
    has_picture_at(&api, &elsewhere.has_picture("one", WEBP));
    assert_eq!(
        picture_after_asking(&api, &token(&api, true)).await,
        Value::Null
    );
    assert_eq!(elsewhere.picture_requests(), 0);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_app_that_may_not_see_the_profile_neither_removes_nor_delays_the_picture(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    let address = api.issuer.has_picture("one", WEBP);
    api.issuer
        .answers_about(TINE, json!({"sub": TINE, "name": "Tine"}));
    let (hermes, web) = (token(&api, false), token(&api, true));
    assert_eq!(picture_after_asking(&api, &hermes).await, Value::Null);

    has_picture_at(&api, &address);
    let picture = picture_after_asking(&api, &web).await;
    assert!(picture.is_string());

    let api = Api::with_issuer(pool, api.issuer, common::eager());
    api.issuer
        .answers_about(TINE, json!({"sub": TINE, "name": "Tine"}));
    assert_eq!(picture_after_asking(&api, &hermes).await, picture);
}
