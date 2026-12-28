#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use std::collections::HashMap;

use axum::http::StatusCode;
use common::*;
use serde_json::{Value, json};
use server::{Channels, KeyRefresh, McpUrl, SignIn, TrustedIssuer};
use sqlx::PgPool;

const RAUTHY: &str = "http://localhost:8444/auth/v1/";
const TEST_PASSWORD: &str = "local-Only-password-1";

fn secret_of(client: &str) -> String {
    let clients: Value =
        serde_json::from_str(include_str!("../../../rauthy/clients.json")).unwrap();
    let client = clients
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == client)
        .unwrap();
    client["secret"]["Plain"].as_str().unwrap().to_owned()
}

async fn token_reply(client: &str, extra: &[(&str, &str)]) -> Value {
    let secret = secret_of(client);
    let mut form = HashMap::from([("client_id", client), ("client_secret", secret.as_str())]);
    form.extend(extra.iter().copied());
    let body = url_encoded(&form);
    reqwest::Client::new()
        .post(format!("{RAUTHY}oidc/token"))
        .header("user-agent", "local-test")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

fn url_encoded(form: &HashMap<&str, &str>) -> String {
    let mut url = reqwest::Url::parse("http://localhost").unwrap();
    url.query_pairs_mut().extend_pairs(form);
    url.query().unwrap().to_owned()
}

async fn person(name: &str) -> Value {
    let email = format!("{name}@example.test");
    let login = [
        ("grant_type", "password"),
        ("username", &email),
        ("password", TEST_PASSWORD),
    ];
    token_reply("sysler-dev", &login).await
}

fn access_token(reply: &Value) -> &str {
    reply["access_token"].as_str().unwrap()
}

#[ignore = "needs a local Rauthy: docker compose up -d rauthy"]
#[sqlx::test(migrator = "server::MIGRATOR")]
async fn people_and_scripts_sign_in_through_rauthy_and_share_a_project(pool: PgPool) {
    let audiences = ["sysler-dev", "sysler-script"];
    let trusted = TrustedIssuer::new(RAUTHY, audiences).unwrap();
    let mcp_url = McpUrl::new(MCP_URL).unwrap();
    let sign_in = SignIn::new(vec![trusted], mcp_url, KeyRefresh::default()).unwrap();
    let api = Api::new(pool.clone()).await.served_by(server::router(
        pool,
        sign_in,
        Channels::default(),
        calendar_key(),
    ));

    let allan = person("allan").await;
    let created = api
        .act_with(access_token(&allan), 1, create_project(HOME, "Home"))
        .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.body);

    let id_token = allan["id_token"].as_str().unwrap();
    assert_eq!(
        api.get_with(id_token, "/v1/me").await.status,
        StatusCode::UNAUTHORIZED
    );

    let script_login = [("grant_type", "client_credentials")];
    let script = token_reply("sysler-script", &script_login).await;
    for (position, (token, kind)) in
        (2_u128..).zip([(person("partner").await, "person"), (script, "script")])
    {
        let token = access_token(&token);
        let me = api.get_with(token, "/v1/me").await.body;
        assert_eq!(me["kind"], kind);
        assert_eq!(api.get_with(token, "/v1/projects").await.body, json!([]));
        let share = json!({
            "type": "set_member", "project": uuid(HOME), "user": me["id"], "role": "editor",
        });
        let shared = api.act_with(access_token(&allan), position, share).await;
        assert_eq!(shared.status, StatusCode::OK, "{}", shared.body);
        assert_eq!(
            api.get_with(token, "/v1/projects").await.body[0]["name"],
            "Home"
        );
    }

    assert!(person("outsider").await["access_token"].is_null());
}
