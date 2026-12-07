use std::collections::HashMap;
use std::sync::Arc;

use laravel::http::{IntoResponse, Method, Redirect, Request, Response, header};
use laravel::routing::Params;
use rust_wire::{Component, PageRenderer, UpdateProcessor, WireError, WireRequest, WireResponse};
use serde_json::Value;

/// Where [`Provider`](crate::Provider) serves the client files.
// ponytail: an app served under a sub-path needs the prefix here
const ASSETS_URL: &str = "/vendor/rust-wire";

/// The handler of a component's page and updates.
pub struct ComponentHandler;

impl ComponentHandler {
    /// GET renders the component, POST updates it.
    pub async fn handle_component<ComponentType: Component>(
        Params(parameters): Params<HashMap<String, String>>,
        request: Request,
    ) -> laravel::Result<Response> {
        let is_post = request.method() == Method::POST;
        // The body is copied out because the request moves into `WireRequest`.
        let body = request.content().cloned().unwrap_or_default();
        let wire_request = Self::build_wire_request(request)?;
        let response = if is_post {
            UpdateProcessor::process_update::<ComponentType>(wire_request, &body).await
        } else {
            let parameters = parameters.into_iter().map(|(name, value)| (name, Value::String(value))).collect();
            PageRenderer::render_page::<ComponentType>(wire_request, parameters).await
        };
        Ok(match response.map_err(Self::convert_error)? {
            WireResponse::Html(html) => ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response(),
            WireResponse::Json(json) => ([(header::CONTENT_TYPE, "application/json")], json).into_response(),
            WireResponse::Redirect(url) => Redirect::to(url).into_response(),
        })
    }

    fn build_wire_request(request: Request) -> laravel::Result<WireRequest> {
        let read_header = |name: &str| request.header(name).map(str::to_owned);
        // `origin()` honours trusted proxies and keeps the port.
        let origin = request.origin();
        Ok(WireRequest {
            host: origin.split_once("://").map_or(origin.as_str(), |(_, host)| host).to_owned(),
            path: request.path().to_owned(),
            query: request.uri().query().unwrap_or_default().to_owned(),
            origin: read_header("origin"),
            fetch_site: read_header("sec-fetch-site"),
            has_wire_header: read_header("x-rw").is_some(),
            // A route outside the `web` group has no session, so no token.
            csrf_token: laravel::session::csrf_token().unwrap_or_default(),
            assets_url: ASSETS_URL.to_owned(),
            signing_key: request.encrypter()?.key().to_vec(),
            host_request: Arc::new(request),
        })
    }

    /// The framework's own errors go back untouched.
    fn convert_error(error: WireError) -> laravel::Error {
        if let Some(message) = error.get_public_message() {
            return laravel::abort_with(error.get_status(), message);
        }
        // Not `abort_with`: the message of an internal error must not reach the browser.
        let message = error.get_message();
        match error {
            WireError::Application(application) => match application.into_source().downcast::<laravel::Error>() {
                Ok(original) => *original,
                Err(_) => laravel::Error::msg(message),
            },
            _ => laravel::Error::msg(message),
        }
    }
}
