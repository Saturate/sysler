use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};

use super::{Api, Reply, push::base64};

#[derive(Clone)]
pub struct App {
    pub username: String,
    pub password: String,
}

impl App {
    pub fn of(made: &Reply) -> Self {
        assert_eq!(made.status, StatusCode::OK, "{}", made.body);
        let text = |name: &str| made.body[name].as_str().unwrap().to_owned();
        Self {
            username: text("username"),
            password: text("password"),
        }
    }

    pub fn header(&self) -> String {
        let pair = format!("{}:{}", self.username, self.password);
        format!("Basic {}", base64(pair.as_bytes()))
    }

    pub async fn get(&self, api: &Api, path: &str) -> Reply {
        self.ask(api, Method::GET, path).await
    }

    pub async fn ask(&self, api: &Api, method: Method, path: &str) -> Reply {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("authorization", self.header())
            .body(Body::empty())
            .unwrap();
        api.send(request).await
    }
}
