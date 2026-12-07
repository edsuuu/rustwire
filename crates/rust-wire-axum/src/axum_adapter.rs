use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, OriginalUri, Path};
use axum::http::request::Parts;
use axum::http::{StatusCode, header};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{MethodRouter, get};
use rust_wire::{ClientAssets, Component, ConfigurationError, PageRenderer, RequestLimits, UpdateProcessor};
use rust_wire::{WireError, WireRequest, WireResponse};
use serde_json::Value;

use crate::CsrfToken;

static SIGNING_KEY: OnceLock<Vec<u8>> = OnceLock::new();

/// Serves `rust-wire` components with axum.
pub struct AxumAdapter;

impl AxumAdapter {
    /// Sets the signing key, once.
    ///
    /// # Panics
    ///
    /// When the key has fewer than 32 bytes or on a second call.
    pub fn initialize(key: &[u8]) {
        assert!(key.len() >= 32, "the rust-wire key needs at least 32 bytes");
        assert!(SIGNING_KEY.set(key.to_vec()).is_ok(), "`AxumAdapter::initialize` was called twice");
    }

    /// GET renders the component, POST updates it. In a router with state use
    /// `create_page_route::<C>().with_state(())`.
    pub fn create_page_route<ComponentType: Component>() -> MethodRouter {
        get(Self::show_page::<ComponentType>)
            .post(Self::update_page::<ComponentType>)
            .layer(DefaultBodyLimit::max(RequestLimits::MAXIMUM_BODY_BYTES))
    }

    /// `GET /_rw/{version}/{file}`. `merge` it into the root router, not into a nested one.
    pub fn create_asset_router<State: Clone + Send + Sync + 'static>() -> Router<State> {
        Router::new().route("/_rw/{version}/{file}", get(Self::serve_asset))
    }

    async fn serve_asset(Path((version, file)): Path<(String, String)>) -> Response {
        match ClientAssets::find_file(&file).filter(|_| version == ClientAssets::VERSION) {
            Some((content_type, bytes)) => {
                let cache = "public, max-age=31536000, immutable";
                ([(header::CONTENT_TYPE, content_type), (header::CACHE_CONTROL, cache)], bytes).into_response()
            }
            None => StatusCode::NOT_FOUND.into_response(),
        }
    }

    async fn show_page<ComponentType: Component>(
        parameters: Option<Path<HashMap<String, String>>>,
        parts: Parts,
    ) -> Result<Response, Response> {
        let parameters = parameters.map(|Path(parameters)| parameters).unwrap_or_default();
        let parameters = parameters.into_iter().map(|(name, value)| (name, Value::String(value))).collect();
        let request = Self::build_wire_request(parts).map_err(Self::build_error_response)?;
        PageRenderer::render_page::<ComponentType>(request, parameters)
            .await
            .map(Self::build_response)
            .map_err(Self::build_error_response)
    }

    async fn update_page<ComponentType: Component>(parts: Parts, body: Bytes) -> Result<Response, Response> {
        let request = Self::build_wire_request(parts).map_err(Self::build_error_response)?;
        UpdateProcessor::process_update::<ComponentType>(request, &body)
            .await
            .map(Self::build_response)
            .map_err(Self::build_error_response)
    }

    fn build_wire_request(parts: Parts) -> rust_wire::Result<WireRequest> {
        let read_header = |name: &str| parts.headers.get(name).and_then(|value| value.to_str().ok()).map(str::to_owned);
        // A nested router sees a stripped path.
        let uri = parts.extensions.get::<OriginalUri>().map_or(&parts.uri, |original| &original.0);
        Ok(WireRequest {
            // HTTP/2 has `:authority` instead of `Host`.
            host: read_header("host").or_else(|| uri.authority().map(ToString::to_string)).unwrap_or_default(),
            path: uri.path().to_owned(),
            query: uri.query().unwrap_or_default().to_owned(),
            origin: read_header("origin"),
            fetch_site: read_header("sec-fetch-site"),
            has_wire_header: parts.headers.contains_key("x-rw"),
            csrf_token: parts.extensions.get::<CsrfToken>().map(|token| token.0.clone()).unwrap_or_default(),
            assets_url: format!("/_rw/{}", ClientAssets::VERSION),
            signing_key: SIGNING_KEY.get().ok_or(ConfigurationError::MissingSigningKey)?.clone(),
            host_request: Arc::new(parts),
        })
    }

    fn build_response(response: WireResponse) -> Response {
        match response {
            WireResponse::Html(html) => Html(html).into_response(),
            WireResponse::Json(json) => ([(header::CONTENT_TYPE, "application/json")], json).into_response(),
            WireResponse::Redirect(url) => Redirect::to(&url).into_response(),
        }
    }

    fn build_error_response(error: WireError) -> Response {
        let status = StatusCode::from_u16(error.get_status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        match error.get_public_message() {
            Some(message) => (status, message).into_response(),
            None => {
                eprintln!("rust-wire: {}", error.get_message());
                (status, status.canonical_reason().unwrap_or("Server Error")).into_response()
            }
        }
    }
}
