//! O adaptador do axum 0.8.
//!
//! [`init`] define a chave uma vez, [`page`] atende GET e POST de um componente e [`assets`] serve o
//! cliente. Um `route_layer` na rota protege a página e as atualizações. Para ler dados de
//! autenticação numa action: `cx.host::<axum::http::request::Parts>().extensions`. Estado da
//! aplicação chega do mesmo jeito, com uma camada `Extension`.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use ::axum::Router;
use ::axum::body::Bytes;
use ::axum::extract::{DefaultBodyLimit, OriginalUri, Path};
use ::axum::http::request::Parts;
use ::axum::http::{StatusCode, header};
use ::axum::response::{Html, IntoResponse, Redirect, Response};
use ::axum::routing::{MethodRouter, get};
use serde_json::Value;

use crate::{Component, Error, MAX_BODY, Reply, Req, Result, VERSION};

static KEY: OnceLock<Vec<u8>> = OnceLock::new();

/// O token de CSRF da própria aplicação, inserido como extensão da requisição. O cliente o devolve em
/// `X-CSRF-TOKEN`.
#[derive(Debug, Clone)]
pub struct CsrfToken(pub String);

/// Define a chave de assinatura, uma única vez.
///
/// # Panics
///
/// Quando a chave tem menos de 32 bytes ou numa segunda chamada.
pub fn init(key: &[u8]) {
    assert!(key.len() >= 32, "the rust-wire key needs at least 32 bytes");
    assert!(KEY.set(key.to_vec()).is_ok(), "`rust_wire::axum::init` was called twice");
}

/// GET renderiza `C`, POST o atualiza. Num router com estado use `page::<C>().with_state(())`.
pub fn page<C: Component>() -> MethodRouter {
    get(show::<C>).post(act::<C>).layer(DefaultBodyLimit::max(MAX_BODY))
}

/// `GET /_rw/{version}/{file}`. Faça o `merge` no router raiz, não dentro de um router aninhado.
pub fn assets<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new().route("/_rw/{version}/{file}", get(asset))
}

async fn asset(Path((version, file)): Path<(String, String)>) -> Response {
    match crate::asset(&file).filter(|_| version == VERSION) {
        Some((kind, bytes)) => {
            let cache = "public, max-age=31536000, immutable";
            ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, cache)], bytes).into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn show<C: Component>(params: Option<Path<HashMap<String, String>>>, parts: Parts) -> Result<Response> {
    let params = params.map(|Path(params)| params).unwrap_or_default();
    let params = params.into_iter().map(|(name, value)| (name, Value::String(value))).collect();
    Ok(respond(crate::page::<C>(request(parts)?, params).await?))
}

async fn act<C: Component>(parts: Parts, body: Bytes) -> Result<Response> {
    Ok(respond(crate::update::<C>(request(parts)?, &body).await?))
}

fn request(parts: Parts) -> Result<Req> {
    let header = |name: &str| parts.headers.get(name).and_then(|value| value.to_str().ok()).map(str::to_owned);
    // A nested router sees a stripped path.
    let uri = parts.extensions.get::<OriginalUri>().map_or(&parts.uri, |original| &original.0);
    Ok(Req {
        // HTTP/2 has `:authority` instead of `Host`.
        host: header("host").or_else(|| uri.authority().map(ToString::to_string)).unwrap_or_default(),
        path: uri.path().to_owned(),
        query: uri.query().unwrap_or_default().to_owned(),
        origin: header("origin"),
        fetch_site: header("sec-fetch-site"),
        marked: parts.headers.contains_key("x-rw"),
        csrf: parts.extensions.get::<CsrfToken>().map(|token| token.0.clone()).unwrap_or_default(),
        assets: format!("/_rw/{VERSION}"),
        key: KEY.get().ok_or_else(|| Error::http(500, "call `rust_wire::axum::init(key)` before serving"))?.clone(),
        host_request: Arc::new(parts),
    })
}

fn respond(reply: Reply) -> Response {
    match reply {
        Reply::Html(html) => Html(html).into_response(),
        Reply::Json(json) => ([(header::CONTENT_TYPE, "application/json")], json).into_response(),
        Reply::Redirect(url) => Redirect::to(&url).into_response(),
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let status = StatusCode::from_u16(self.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        if status.is_server_error() {
            eprintln!("rust-wire: {}", self.message);
            return (status, status.canonical_reason().unwrap_or("Server Error")).into_response();
        }
        (status, self.message).into_response()
    }
}
