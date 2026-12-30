use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};

use io_webdav::rfc4918::{
    WebdavMultistatus, WebdavPropItem, WebdavResponseEntry, parse_multistatus,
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

pub struct Found(WebdavMultistatus);
pub struct Shown<'a>(&'a WebdavResponseEntry);

impl App {
    pub async fn dav(&self, api: &Api, method: &str, path: &str, depth: u8, body: &str) -> Reply {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("authorization", self.header())
            .header("depth", u16::from(depth))
            .header("content-type", "application/xml; charset=utf-8")
            .body(Body::from(body.to_owned()))
            .unwrap();
        api.send(request).await
    }

    pub async fn add(&self, api: &Api, path: &str, file: &str) -> Reply {
        let request = Request::builder()
            .method(Method::PUT)
            .uri(path)
            .header("authorization", self.header())
            .header("content-type", "text/calendar; charset=utf-8")
            .header("if-none-match", "*")
            .body(Body::from(file.to_owned()))
            .unwrap();
        api.send(request).await
    }

    pub async fn save(&self, api: &Api, path: &str, seen: Option<&str>, file: &str) -> Reply {
        let mut request = Request::builder()
            .method(Method::PUT)
            .uri(path)
            .header("authorization", self.header())
            .header("content-type", "text/calendar; charset=utf-8");
        if let Some(version) = seen {
            request = request.header("if-match", version);
        }
        let request = request.body(Body::from(file.to_owned())).unwrap();
        api.send(request).await
    }

    pub async fn found(&self, api: &Api, method: &str, path: &str, depth: u8, body: &str) -> Found {
        let reply = self.dav(api, method, path, depth, body).await;
        assert_eq!(reply.status, StatusCode::MULTI_STATUS, "{}", reply.body);
        assert_eq!(
            reply.headers["content-type"],
            "application/xml; charset=utf-8"
        );
        Found(parse_multistatus(reply.body.as_str().unwrap()).unwrap())
    }
}

impl Found {
    pub fn hrefs(&self) -> Vec<String> {
        let responses = self.0.responses.iter();
        responses.map(|response| response.href.clone()).collect()
    }

    pub fn gone(&self) -> Vec<String> {
        let responses = self.0.responses.iter();
        let gone = responses.filter(|response| response.status == Some(404));
        gone.map(|response| response.href.clone()).collect()
    }

    pub fn of(&self, href: &str) -> Shown<'_> {
        let mut responses = self.0.responses.iter();
        Shown(responses.find(|response| response.href == href).unwrap())
    }

    pub fn sync_token(&self) -> String {
        self.0.sync_token.clone().unwrap()
    }
}

impl Shown<'_> {
    fn property(&self, name: &str) -> &WebdavPropItem {
        let mut properties = self.0.props.iter();
        let found = properties.find(|property| property.local == name);
        assert!(found.is_some(), "no {name}");
        found.unwrap()
    }

    pub fn text(&self, name: &str) -> String {
        self.property(name).text.clone()
    }

    pub fn children(&self, name: &str) -> Vec<String> {
        let children = self.property(name).children.iter();
        children.map(|child| child.local.clone()).collect()
    }

    pub fn names(&self, name: &str) -> Vec<String> {
        let children = self.property(name).children.iter();
        children.filter_map(|child| child.name.clone()).collect()
    }

    pub fn grandchildren(&self, name: &str) -> Vec<String> {
        let children = self.property(name).children.iter();
        let grandchildren = children.flat_map(|child| child.children.iter());
        grandchildren.map(|child| child.local.clone()).collect()
    }

    pub fn missing(&self) -> Vec<String> {
        let failures = self.0.failures.iter();
        failures.map(|failure| failure.property.clone()).collect()
    }
}
