//! Server-rendered reactive components for any Rust web app.

use std::any::Any;
use std::fmt::Display;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;

mod context;
#[doc(hidden)]
pub mod engine;
mod render;
mod snapshot;
pub mod testing;

#[cfg(feature = "axum")]
pub mod axum;
#[cfg(feature = "laravel")]
pub mod laravel;

pub use context::{Args, Ctx, Dispatch};
pub use engine::{MAX_BODY, page, update};
#[doc(hidden)]
pub use render::__private;
pub use render::{Render, escape, json};
pub use rust_wire_macros::{Component, actions, template};

/// The result of actions, hooks and rendering.
pub type Result<T = ()> = std::result::Result<T, Error>;
/// Validation errors: field to messages.
pub type Errors = std::collections::BTreeMap<String, Vec<String>>;
/// A boxed, sendable future.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A failed request. Deliberately NOT `Display`/`std::error::Error`, so the blanket `From` is coherent.
#[derive(Debug)]
pub struct Error {
    /// HTTP status.
    pub status: u16,
    /// What went wrong.
    pub message: String,
    /// The original error.
    pub source: Option<Box<dyn Any + Send + Sync>>,
}

impl Error {
    /// An error answered with `status`.
    pub fn http(status: u16, message: impl Into<String>) -> Self {
        Self { status, message: message.into(), source: None }
    }
}

impl<E: Display + Send + Sync + 'static> From<E> for Error {
    fn from(error: E) -> Self {
        Self { status: 500, message: error.to_string(), source: Some(Box::new(error)) }
    }
}

/// What the engine needs from one HTTP request. Built by an adapter.
pub struct Req {
    /// `Host` header value.
    pub host: String,
    /// Path as requested.
    pub path: String,
    /// Raw query, `""` when none.
    pub query: String,
    /// `Origin` header.
    pub origin: Option<String>,
    /// `Sec-Fetch-Site` header.
    pub fetch_site: Option<String>,
    /// `X-RW` header present.
    pub marked: bool,
    /// Token handed to the browser, `""` = none.
    pub csrf: String,
    /// Asset base URL without trailing slash, e.g. `/_rw/0.1.0`.
    pub assets: String,
    /// HMAC key, at least 32 bytes.
    pub key: Vec<u8>,
    /// What `cx.host::<T>()` downcasts.
    pub host_request: Arc<dyn Any + Send + Sync>,
}

/// What the adapter answers with.
#[derive(Debug)]
pub enum Reply {
    /// A page.
    Html(String),
    /// An update response.
    Json(String),
    /// A redirect on the page GET.
    Redirect(String),
}

/// The crate version, part of the asset URLs.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// One of the embedded client files: `(content type, bytes)`.
pub fn asset(file: &str) -> Option<(&'static str, &'static [u8])> {
    const JS: &str = "text/javascript; charset=utf-8";
    Some(match file {
        "rw.js" => (JS, include_bytes!("../assets/rw.js")),
        "rw.css" => ("text/css; charset=utf-8", include_bytes!("../assets/rw.css")),
        "rust_wire_client.js" => (JS, include_bytes!("../assets/rust_wire_client.js")),
        "rust_wire_client_bg.wasm" => ("application/wasm", include_bytes!("../assets/rust_wire_client_bg.wasm")),
        _ => return None,
    })
}

/// The update entry point of one component type.
pub type UpdateFn = fn(engine::UpdateRequest) -> BoxFuture<'static, Result<engine::Updated>>;

/// A component. Implemented by `#[derive(Component)]`.
pub trait Component: Actions + Default + Serialize + DeserializeOwned + Send + Sync + 'static {
    /// Name in snapshots and `dispatch_to`.
    const NAME: &'static str;
    /// Page title.
    const TITLE: &'static str = "";
    /// Fields the browser cannot change.
    const LOCKED: &'static [&'static str] = &[];
    /// `(field, query key)` mirrored in the query string.
    const URL: &'static [(&'static str, &'static str)] = &[];

    /// The document around a page component.
    fn layout(title: &str, body: &str) -> String {
        render::bare_document(title, body)
    }

    /// Appends the view to `out`.
    fn render(&self, cx: &mut Render, out: &mut String) -> impl Future<Output = Result> + Send;

    /// The update entry of the component called `name` if it is this one or one nested (at any
    /// depth) in its view, so a route can only update what it can render.
    fn find(name: &str, depth: u8) -> Option<UpdateFn>;
}

/// The behaviour of a component. Implemented by `#[rust_wire::actions]`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no `#[rust_wire::actions]` impl block",
    note = "add `#[rust_wire::actions] impl {Self} {{}}` next to the component"
)]
pub trait Actions: Sized + Send {
    /// `(event, method)` for every `#[on("event")]`.
    const LISTENERS: &'static [(&'static str, &'static str)] = &[];

    /// Runs the user's `mount`.
    fn mount(&mut self, cx: &mut Ctx, args: Args) -> impl Future<Output = Result> + Send {
        let _ = (cx, args);
        async { Ok(()) }
    }

    /// Runs the user's `updated` hooks for `path`.
    fn updated(&mut self, cx: &mut Ctx, path: &str) -> impl Future<Output = Result> + Send {
        let _ = (cx, path);
        async { Ok(()) }
    }

    /// Calls an action. `false` means there is no such action.
    fn call(&mut self, cx: &mut Ctx, method: &str, args: Args) -> impl Future<Output = Result<bool>> + Send {
        let _ = (cx, method, args);
        async { Ok(false) }
    }
}
