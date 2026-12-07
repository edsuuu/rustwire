#![cfg(feature = "axum")]
//! The axum adapter behind real routing and middleware.

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use rust_wire::engine::update_boxed;
use rust_wire::{Actions, Args, Component, Ctx, MAX_BODY, Render, Result, UpdateFn, VERSION};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tower::ServiceExt;

#[derive(Default, Serialize, Deserialize)]
struct Hello {
    name: String,
}

impl Actions for Hello {
    async fn call(&mut self, cx: &mut Ctx, method: &str, _args: Args) -> Result<bool> {
        let path = cx.host::<axum::http::request::Parts>().uri.path().to_owned();
        if method != "greet" {
            return Ok(false);
        }
        self.name = format!("greeted at {path}");
        Ok(true)
    }
}

impl Component for Hello {
    const NAME: &'static str = "hello";

    async fn render(&self, _cx: &mut Render, out: &mut String) -> Result {
        out.push_str(&format!("<p>{}</p>", rust_wire::escape(&self.name)));
        Ok(())
    }

    fn find(name: &str, depth: u8) -> Option<UpdateFn> {
        (depth > 0 && name == Self::NAME).then_some(update_boxed::<Self> as UpdateFn)
    }
}

async fn guard(headers: HeaderMap, request: Request, next: Next) -> Response {
    if !headers.contains_key("x-user") {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    next.run(request).await
}

fn app() -> Router {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| rust_wire::axum::init(&[3; 32]));
    let pages = Router::new().route("/hello/{name}", rust_wire::axum::page::<Hello>()).route_layer(from_fn(guard));
    Router::new().nest("/app", pages).merge(rust_wire::axum::assets())
}

async fn send(request: Request) -> (StatusCode, HeaderMap, String) {
    let response = app().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let body = to_bytes(body, usize::MAX).await.unwrap();
    (parts.status, parts.headers, String::from_utf8_lossy(&body).into_owned())
}

fn request(method: &str, uri: &str, headers: &[(&str, &str)], body: impl Into<Body>) -> Request {
    let mut request = Request::builder().method(method).uri(uri).header("host", "example.com");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    request.body(body.into()).unwrap()
}

#[tokio::test]
async fn the_route_middleware_guards_the_page_and_its_updates() {
    let url = "/app/hello/ada?x=1";
    let user = ("x-user", "1");
    let (status, _, html) = send(request("GET", url, &[user], Body::empty())).await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains(">ada</p>"), "the route parameter fills the field: {html}");
    assert!(html.contains(&format!("src=\"/_rw/{VERSION}/rw.js\" data-rw-url=\"{url}\"")), "{html}");
    let snapshot = html.split("rw:snapshot=\"").nth(1).unwrap().split('"').next().unwrap();
    let snapshot = snapshot.replace("&quot;", "\"").replace("&amp;", "&");
    let body = json!({ "v": 1, "components": [{ "snapshot": snapshot, "calls": [{ "m": "greet" }] }] }).to_string();

    let headers = [("x-rw", "1"), ("content-type", "application/json"), ("origin", "http://example.com")];
    let (status, ..) = send(request("POST", url, &headers, body.clone())).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let guarded: Vec<_> = headers.into_iter().chain([user]).collect();
    let (status, answered, json) = send(request("POST", url, &guarded, body.clone())).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(answered["content-type"], "application/json");
    let json: Value = serde_json::from_str(&json).unwrap();
    assert!(json["components"][0]["html"].as_str().unwrap().contains("greeted at /hello/ada"));

    let (status, ..) = send(request("POST", url, &[user], body)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, ..) = send(request("POST", url, &guarded, vec![b' '; MAX_BODY + 1])).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn assets_are_served_with_their_content_types() {
    for (file, kind) in [
        ("rw.js", "text/javascript; charset=utf-8"),
        ("rw.css", "text/css; charset=utf-8"),
        ("rust_wire_client.js", "text/javascript; charset=utf-8"),
        ("rust_wire_client_bg.wasm", "application/wasm"),
    ] {
        let (status, headers, _) = send(request("GET", &format!("/_rw/{VERSION}/{file}"), &[], Body::empty())).await;
        assert_eq!(status, StatusCode::OK, "{file}");
        assert_eq!(headers["content-type"], kind);
        assert_eq!(headers["cache-control"], "public, max-age=31536000, immutable");
    }
    for uri in [format!("/_rw/{VERSION}/nope"), "/_rw/0.0.0/rw.js".to_owned()] {
        assert_eq!(send(request("GET", &uri, &[], Body::empty())).await.0, StatusCode::NOT_FOUND);
    }
}
