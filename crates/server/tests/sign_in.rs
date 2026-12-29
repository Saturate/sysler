#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use std::time::Duration;

use axum::{body::Body, http::Method, http::Request, http::StatusCode};
use common::{
    issuer::{Signer, TestIssuer},
    *,
};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode, get_current_timestamp};
use serde_json::{Value, json};
use server::{KeyRefresh, TrustedIssuer};
use sqlx::PgPool;

fn with(mut claims: Value, name: &str, value: Value) -> Value {
    claims[name] = value;
    claims
}

fn without(mut claims: Value, name: &str) -> Value {
    claims.as_object_mut().unwrap().remove(name);
    claims
}

fn tampered(token: &str, claims: &Value) -> String {
    let parts: Vec<&str> = token.split('.').collect();
    let unsigned = encode(
        &Header::default(),
        claims,
        &EncodingKey::from_secret(&[7; 64]).unwrap(),
    )
    .unwrap();
    let payload = unsigned.split('.').nth(1).unwrap().to_owned();
    format!("{}.{payload}.{}", parts[0], parts[2])
}

fn signed_with_the_public_key_as_a_secret(signer: &Signer, claims: &Value) -> String {
    let public = signer.jwk()["x"].as_str().unwrap().to_owned();
    let mut header = Header::new(Algorithm::HS256);
    header.kid = Some(signer.key_id.clone());
    header.typ = Some("at+jwt".to_owned());
    encode(
        &header,
        claims,
        &EncodingKey::from_secret(public.as_bytes()).unwrap(),
    )
    .unwrap()
}

fn forged_tokens(issuer: &TestIssuer) -> Vec<(&'static str, String)> {
    let good = issuer.claims("allan");
    let now = get_current_timestamp();
    let own_key_with_the_real_name = Signer {
        key_id: issuer.signer.key_id.clone(),
        ..Signer::numbered(66)
    };
    let unsigned = "eyJhbGciOiJub25lIiwidHlwIjoiYXQrand0In0";
    let payload = issuer.token(&good).split('.').nth(1).unwrap().to_owned();
    vec![
        ("empty", String::new()),
        ("garbage", "a.b.c".to_owned()),
        (
            "expired",
            issuer.token(&with(good.clone(), "exp", json!(now - 120))),
        ),
        (
            "not valid yet",
            issuer.token(&with(good.clone(), "nbf", json!(now + 300))),
        ),
        ("no expiry", issuer.token(&without(good.clone(), "exp"))),
        (
            "other issuer",
            issuer.token(&with(good.clone(), "iss", json!("https://evil.test/"))),
        ),
        ("no issuer", issuer.token(&without(good.clone(), "iss"))),
        (
            "other audience",
            issuer.token(&with(good.clone(), "aud", json!("other-app"))),
        ),
        ("no audience", issuer.token(&without(good.clone(), "aud"))),
        (
            "nobody",
            issuer.token(&without(without(good.clone(), "sub"), "client_id")),
        ),
        ("ID token", issuer.signer.sign(Some("JWT"), &good)),
        ("untyped token", issuer.signer.sign(None, &good)),
        (
            "unknown key",
            Signer::numbered(67).sign(Some("at+jwt"), &good),
        ),
        (
            "forged key",
            own_key_with_the_real_name.sign(Some("at+jwt"), &good),
        ),
        (
            "changed claims",
            tampered(&issuer.token(&good), &with(good.clone(), "sub", json!("x"))),
        ),
        (
            "symmetric",
            signed_with_the_public_key_as_a_secret(&issuer.signer, &good),
        ),
        ("unsigned", format!("{unsigned}.{payload}.")),
    ]
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn every_kind_of_bad_token_is_refused(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    let good = api.issuer.token(&api.issuer.claims("allan"));
    assert_eq!(
        api.get_with(&good, "/v1/projects").await.status,
        StatusCode::OK
    );

    for (name, token) in forged_tokens(&api.issuer) {
        for reply in [
            api.get_with(&token, "/v1/projects").await,
            api.act_with(&token, 1, create_project(HOME, "Home")).await,
        ] {
            assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{name}");
            assert!(
                reply.headers["www-authenticate"]
                    .to_str()
                    .unwrap()
                    .starts_with("Bearer")
            );
            assert!(
                token.is_empty() || !reply.body.to_string().contains(&token),
                "{name}"
            );
        }
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn the_old_development_header_does_nothing(pool: PgPool) {
    let api = Api::new(pool).await;
    let request = Request::get("/v1/projects")
        .header("x-dev-user", uuid(ALLAN))
        .body(Body::empty())
        .unwrap();
    assert_eq!(api.send(request).await.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn each_scope_allows_only_its_own_kind_of_request(pool: PgPool) {
    let api = Api::new(pool).await;
    let token = |scope: &str| {
        let claims = with(api.issuer.claims(&uuid(ALLAN)), "scope", json!(scope));
        api.issuer.token(&claims)
    };
    let (read, write) = (StatusCode::OK, StatusCode::OK);
    let refused = StatusCode::FORBIDDEN;
    for (position, (scope, may_read, may_write)) in (1_u128..).zip([
        ("openid sysler:read sysler:write", read, write),
        ("sysler:read", read, refused),
        ("sysler:write", refused, write),
        ("openid profile", refused, refused),
        ("sysler:reader sysler:write-all", refused, refused),
    ]) {
        let token = token(scope);
        let reading = api.get_with(&token, "/v1/projects").await;
        assert_eq!(reading.status, may_read, "{scope}");
        let action = create_project(HOME + position, "Home");
        let writing = api.act_with(&token, position, action).await;
        assert_eq!(writing.status, may_write, "{scope}");
        if may_write == refused {
            let challenge = writing.headers["www-authenticate"].to_str().unwrap();
            assert!(challenge.contains("insufficient_scope"), "{challenge}");
            assert!(challenge.contains("sysler:write"), "{challenge}");
        }
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_token_for_several_audiences_is_accepted_when_one_is_ours(pool: PgPool) {
    let api = Api::new(pool).await;
    let claims = api.issuer.claims("allan");
    let ours = with(claims.clone(), "aud", json!(["other-app", "sysler-web"]));
    let theirs = with(claims, "aud", json!(["other-app", "another-app"]));
    let (ours, theirs) = (api.issuer.token(&ours), api.issuer.token(&theirs));
    assert_eq!(api.get_with(&ours, "/v1/me").await.status, StatusCode::OK);
    assert_eq!(
        api.get_with(&theirs, "/v1/me").await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_new_signing_key_is_picked_up_and_the_old_one_stops_working(pool: PgPool) {
    let api = Api::new(pool).await;
    let claims = api.issuer.claims("allan");
    let old = api.issuer.token(&claims);
    assert_eq!(api.get_with(&old, "/v1/me").await.status, StatusCode::OK);

    let newer = Signer::numbered(2);
    api.issuer.publish(&newer);
    let new = newer.sign(Some("at+jwt"), &claims);
    assert_eq!(api.get_with(&new, "/v1/me").await.status, StatusCode::OK);
    assert_eq!(
        api.get_with(&old, "/v1/me").await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn made_up_keys_do_not_flood_the_sign_in_server(pool: PgPool) {
    let issuer = TestIssuer::start().await;
    let api = Api::with_issuer(pool, issuer, KeyRefresh::default());
    let claims = api.issuer.claims("allan");
    for seed in 10..40 {
        let forged = Signer::numbered(seed).sign(Some("at+jwt"), &claims);
        assert_eq!(
            api.get_with(&forged, "/v1/me").await.status,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(api.issuer.key_requests(), 1);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_sign_in_server_outage_is_not_reported_as_a_bad_token(pool: PgPool) {
    let api = Api::new(pool).await;
    api.issuer.go_down();
    let reply = api.get(ALLAN, "/v1/me").await;
    assert_eq!(reply.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(reply.body["error"], "sign_in_unavailable");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn people_already_signed_in_keep_working_during_an_outage(pool: PgPool) {
    let api = Api::new(pool).await;
    assert_eq!(api.get(ALLAN, "/v1/me").await.status, StatusCode::OK);
    api.issuer.go_down();
    let unknown_key = Signer::numbered(9).sign(Some("at+jwt"), &api.issuer.claims("allan"));
    assert_eq!(
        api.get_with(&unknown_key, "/v1/me").await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(api.get(ALLAN, "/v1/me").await.status, StatusCode::OK);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn the_same_person_keeps_their_id_even_with_a_new_email(pool: PgPool) {
    let api = Api::new(pool).await;
    let claims = api.issuer.claims("allan");
    let first = api
        .get_with(&api.issuer.token(&claims), "/v1/me")
        .await
        .body;
    let renamed = with(claims, "email", json!("new@example.test"));
    let second = api
        .get_with(&api.issuer.token(&renamed), "/v1/me")
        .await
        .body;
    assert_eq!(first["id"], second["id"]);
    assert_eq!(second["label"], "new@example.test");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_client_that_does_not_know_the_email_does_not_erase_it(pool: PgPool) {
    let api = Api::new(pool).await;
    let claims = api.issuer.claims("allan");
    let before = api
        .get_with(&api.issuer.token(&claims), "/v1/me")
        .await
        .body;
    assert_eq!(before["label"], "allan@example.test");
    let without_email = without(without(claims, "email"), "email_verified");
    let after = api
        .get_with(&api.issuer.token(&without_email), "/v1/me")
        .await
        .body;
    assert_eq!(after, before);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn somebody_without_a_name_is_not_shown_as_a_long_id(pool: PgPool) {
    let api = Api::new(pool).await;
    let claims = without(api.issuer.claims("9m75y7IelFAfm1TVnfKu3e5A"), "email");
    let token = api.issuer.token(&claims);
    let me = api.get_with(&token, "/v1/me").await.body;
    assert_eq!(me["label"], "No name yet (9m75)");
    let people = api.get_with(&token, "/v1/people").await.body;
    let people = people.as_array().unwrap();
    assert!(people.contains(&json!({
        "id": me["id"], "kind": "person", "label": "No name yet (9m75)", "picture": null,
    })));
}

const TINE: &str = "9m75y7IelFAfm1TVnfKu3e5A";

async fn label_after_asking(api: &Api, token: &str) -> Value {
    let asked = api.issuer.questions_about_people();
    api.get_with(token, "/v1/me").await;
    while api.issuer.questions_about_people() == asked {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    api.get_with(token, "/v1/me").await.body["label"].clone()
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_person_is_called_what_the_sign_in_server_calls_them(pool: PgPool) {
    let api = Api::new(pool).await;
    api.issuer
        .answers_about(TINE, json!({"sub": TINE, "name": "Tine Hansen"}));
    let from_hermes = without(api.issuer.claims(TINE), "email");
    let token = api.issuer.token(&from_hermes);
    assert_eq!(label_after_asking(&api, &token).await, "Tine Hansen");
    for _ in 0..5 {
        api.get_with(&token, "/v1/me").await;
    }
    assert_eq!(api.issuer.questions_about_people(), 1);

    let picked = Some(json!({"name": "Tine"}));
    let me = api
        .call_with(&token, Method::PUT, "/v1/me/name", picked)
        .await;
    assert_eq!(me.body["label"], "Tine");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_answer_about_somebody_else_or_an_unusable_name_is_ignored(pool: PgPool) {
    let api = Api::new(pool).await;
    for (subject, answer) in [
        ("other", json!({"sub": "allan", "name": "Allan"})),
        ("blank", json!({"sub": "blank", "name": " "})),
        ("nameless", json!({"sub": "nameless"})),
    ] {
        api.issuer.answers_about(subject, answer);
        let token = api.issuer.token(&api.issuer.claims(subject));
        let label = label_after_asking(&api, &token).await;
        assert_eq!(label, format!("{subject}@example.test"));
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn nobody_waits_for_their_name(pool: PgPool) {
    let api = Api::new(pool).await;
    assert_eq!(api.get(ALLAN, "/v1/me").await.status, StatusCode::OK);
    api.issuer.stop_answering();
    let token = api.issuer.token(&api.issuer.claims("newcomer"));
    let reply = tokio::time::timeout(Duration::from_secs(2), api.get_with(&token, "/v1/me")).await;
    assert_eq!(reply.unwrap().status, StatusCode::OK);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn taking_over_an_email_does_not_take_over_the_account(pool: PgPool) {
    let api = Api::new(pool).await;
    let allan = api.issuer.claims("allan");
    let impostor = with(
        api.issuer.claims("impostor"),
        "email",
        allan["email"].clone(),
    );
    let one = api.get_with(&api.issuer.token(&allan), "/v1/me").await.body;
    let other = api
        .get_with(&api.issuer.token(&impostor), "/v1/me")
        .await
        .body;
    assert_ne!(one["id"], other["id"]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_script_is_its_own_user_and_never_a_person_with_the_same_name(pool: PgPool) {
    let api = Api::new(pool).await;
    let person = with(
        api.issuer.claims("backup"),
        "client_id",
        json!("sysler-web"),
    );
    let script = with(without(person.clone(), "sub"), "client_id", json!("backup"));
    let script_naming_itself = with(script.clone(), "sub", json!("backup"));
    let me = async |claims: &Value| api.get_with(&api.issuer.token(claims), "/v1/me").await.body;
    let (person, script) = (me(&person).await, me(&script).await);
    assert_eq!(person["kind"], "person");
    assert_eq!(script["kind"], "script");
    assert_ne!(person["id"], script["id"]);
    assert_eq!(me(&script_naming_itself).await["id"], script["id"]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_first_sign_in_from_many_devices_at_once_makes_one_person(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    let token = api.issuer.token(&api.issuer.claims("newcomer"));
    let requests: Vec<_> = (0..8)
        .map(|_| {
            let (api, token) = (api.clone(), token.clone());
            tokio::spawn(async move { api.get_with(&token, "/v1/me").await.body["id"].clone() })
        })
        .collect();
    let mut ids = Vec::new();
    for request in requests {
        ids.push(request.await.unwrap());
    }
    assert!(ids[0].is_string());
    assert!(ids.iter().all(|id| *id == ids[0]));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn you_can_share_with_someone_once_they_have_signed_in(pool: PgPool) {
    let api = shared_home(pool).await;
    let too_early = api.act(ALLAN, 10, share(HOME, 0xdead, "editor")).await;
    assert_eq!(too_early.status, StatusCode::CONFLICT);
    assert_eq!(too_early.body["error"], "unknown_person");

    let newcomer = api.issuer.token(&api.issuer.claims("newcomer"));
    let id = api.get_with(&newcomer, "/v1/me").await.body["id"].clone();
    assert_eq!(
        api.get_with(&newcomer, "/v1/projects").await.body,
        json!([])
    );
    let people = api.get(ALLAN, "/v1/people").await.body;
    assert!(
        people
            .as_array()
            .unwrap()
            .iter()
            .any(|person| { person["id"] == id && person["label"] == "newcomer@example.test" })
    );

    let add = json!({"type": "set_member", "project": uuid(HOME), "user": id, "role": "viewer"});
    api.must(ALLAN, 11, add).await;
    let projects = api.get_with(&newcomer, "/v1/projects").await.body;
    assert_eq!(projects[0]["name"], "Home");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn only_an_owner_learns_whether_a_person_exists(pool: PgPool) {
    let api = shared_home(pool).await;
    let unknown = api.act(PARTNER, 10, share(HOME, 0xdead, "editor")).await;
    let known = api.act(PARTNER, 11, share(HOME, STRANGER, "editor")).await;
    assert_eq!(unknown.status, StatusCode::FORBIDDEN);
    assert_eq!(unknown.body, known.body);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_made_up_key_does_not_make_signed_in_people_wait_for_a_slow_server(pool: PgPool) {
    let api = Api::new(pool).await;
    assert_eq!(api.get(ALLAN, "/v1/me").await.status, StatusCode::OK);
    api.issuer.stop_answering();
    let forged = Signer::numbered(9).sign(Some("at+jwt"), &api.issuer.claims("allan"));
    let attacker = api.clone();
    let attack = tokio::spawn(async move { attacker.get_with(&forged, "/v1/me").await.status });
    while api.issuer.key_requests() < 2 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let reply = tokio::time::timeout(Duration::from_secs(2), api.get(ALLAN, "/v1/me")).await;
    attack.abort();
    assert_eq!(reply.unwrap().status, StatusCode::OK);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_unverified_email_is_not_shown_as_the_person(pool: PgPool) {
    let api = Api::new(pool).await;
    let claimed = with(
        api.issuer.claims("impostor"),
        "email",
        json!("allan@example.test"),
    );
    for unverified in [
        with(claimed.clone(), "email_verified", json!(false)),
        without(claimed, "email_verified"),
    ] {
        let me = api
            .get_with(&api.issuer.token(&unverified), "/v1/me")
            .await
            .body;
        assert_eq!(me["label"], "No name yet (impo)");
    }
}

#[test]
fn an_issuer_must_use_https_unless_it_is_this_computer() {
    let trusted = |url: &str| TrustedIssuer::new(url, ["sysler-web"]);
    assert!(trusted("https://id.example.test/auth/v1/").is_ok());
    assert!(trusted("http://localhost:8444/auth/v1/").is_ok());
    assert!(trusted("http://127.0.0.1:8444/").is_ok());
    assert!(trusted("http://id.example.test/").is_err());
    assert!(trusted("http://localhost.evil.test/").is_err());
    assert!(trusted("not a url").is_err());
    assert!(TrustedIssuer::new("https://id.example.test/", Vec::<String>::new()).is_err());
}
