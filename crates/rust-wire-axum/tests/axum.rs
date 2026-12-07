//! The axum adapter behind real routing and middleware.

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use rust_wire::{ActionArguments, Actions, ClientAssets, Component, ComponentContext, HtmlEscaper, RequestLimits};
use rust_wire::{Result, UpdateHandler, UpdateProcessor, ViewRenderer};
use rust_wire_axum::AxumAdapter;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tower::ServiceExt;

#[derive(Default, Serialize, Deserialize)]
struct Hello {
    name: String,
}

impl Actions for Hello {
    async fn call_action(
        &mut self,
        context: &mut ComponentContext,
        method: &str,
        _arguments: ActionArguments,
    ) -> Result<bool> {
        let path = context.get_host_request::<axum::http::request::Parts>().uri.path().to_owned();
        if method == "explode" {
            return Err("database password is wrong".into());
        }
        if method != "greet" {
            return Ok(false);
        }
        self.name = format!("greeted at {path}");
        Ok(true)
    }
}

impl Component for Hello {
    const NAME: &'static str = "hello";

    async fn render(&self, _renderer: &mut ViewRenderer, output: &mut String) -> Result {
        output.push_str(&format!("<p>{}</p>", HtmlEscaper::escape_text(&self.name)));
        Ok(())
    }

    fn find_update_handler(name: &str, depth: u8) -> Option<UpdateHandler> {
        (depth > 0 && name == Self::NAME).then_some(UpdateProcessor::run_boxed_update::<Self> as UpdateHandler)
    }
}

async fn guard(headers: HeaderMap, request: Request, next: Next) -> Response {
    if !headers.contains_key("x-user") {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    next.run(request).await
}

fn build_router() -> Router {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| AxumAdapter::initialize(&[3; 32]));
    let pages =
        Router::new().route("/hello/{name}", AxumAdapter::create_page_route::<Hello>()).route_layer(from_fn(guard));
    Router::new().nest("/app", pages).merge(AxumAdapter::create_asset_router())
}

async fn send_request(request: Request) -> (StatusCode, HeaderMap, String) {
    let response = build_router().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let body = to_bytes(body, usize::MAX).await.unwrap();
    (parts.status, parts.headers, String::from_utf8_lossy(&body).into_owned())
}

fn build_request(method: &str, uri: &str, headers: &[(&str, &str)], body: impl Into<Body>) -> Request {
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
    let version = ClientAssets::VERSION;
    let (status, _, html) = send_request(build_request("GET", url, &[user], Body::empty())).await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains(">ada</p>"), "the route parameter fills the field: {html}");
    assert!(html.contains(&format!("src=\"/_rw/{version}/rw.js\" data-rw-url=\"{url}\"")), "{html}");
    let snapshot = html.split("rw:snapshot=\"").nth(1).unwrap().split('"').next().unwrap();
    let snapshot = snapshot.replace("&quot;", "\"").replace("&amp;", "&");
    let body = json!({ "v": 1, "components": [{ "snapshot": snapshot, "calls": [{ "m": "greet" }] }] }).to_string();

    let headers = [("x-rw", "1"), ("content-type", "application/json"), ("origin", "http://example.com")];
    let (status, ..) = send_request(build_request("POST", url, &headers, body.clone())).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let guarded: Vec<_> = headers.into_iter().chain([user]).collect();
    let (status, answered, json) = send_request(build_request("POST", url, &guarded, body.clone())).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(answered["content-type"], "application/json");
    let json: Value = serde_json::from_str(&json).unwrap();
    assert!(json["components"][0]["html"].as_str().unwrap().contains("greeted at /hello/ada"));

    let (status, ..) = send_request(build_request("POST", url, &[user], body)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, ..) =
        send_request(build_request("POST", url, &guarded, vec![b' '; RequestLimits::MAXIMUM_BODY_BYTES + 1])).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn assets_are_served_with_their_content_types() {
    let version = ClientAssets::VERSION;
    for (file, content_type) in [
        ("rw.js", "text/javascript; charset=utf-8"),
        ("rw.css", "text/css; charset=utf-8"),
        ("rust_wire_client.js", "text/javascript; charset=utf-8"),
        ("rust_wire_client_bg.wasm", "application/wasm"),
    ] {
        let (status, headers, _) =
            send_request(build_request("GET", &format!("/_rw/{version}/{file}"), &[], Body::empty())).await;
        assert_eq!(status, StatusCode::OK, "{file}");
        assert_eq!(headers["content-type"], content_type);
        assert_eq!(headers["cache-control"], "public, max-age=31536000, immutable");
    }
    for uri in [format!("/_rw/{version}/nope"), "/_rw/0.0.0/rw.js".to_owned()] {
        assert_eq!(send_request(build_request("GET", &uri, &[], Body::empty())).await.0, StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn application_messages_stay_on_the_server() {
    let url = "/app/hello/ada";
    let headers = [("x-user", "1"), ("x-rw", "1")];
    let (_, _, html) = send_request(build_request("GET", url, &headers[..1], Body::empty())).await;
    let snapshot = html.split("rw:snapshot=\"").nth(1).unwrap().split('"').next().unwrap();
    let snapshot = snapshot.replace("&quot;", "\"").replace("&amp;", "&");
    let body = json!({ "v": 1, "components": [{ "snapshot": snapshot, "calls": [{ "m": "explode" }] }] }).to_string();
    let (status, _, answer) = send_request(build_request("POST", url, &headers, body)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(answer, "Internal Server Error");
}
