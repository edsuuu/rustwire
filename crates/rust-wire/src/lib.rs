//! Server-rendered reactive components for Rust web apps.
//!
//! > **ALPHA: experimental, do not use in production.** The API and the wire protocol may change in
//! > any release.
//!
//! A component's state travels in a signed *snapshot* inside the page. The browser sends changes to
//! the page's own URL, the server renders again and a WASM client (embedded in this crate) applies
//! the difference to the DOM. You write no JavaScript.
//!
//! This crate knows no web framework. Serve components with [`rust-wire-axum`] or
//! [`rust-wire-laravel`].
//!
//! [`rust-wire-axum`]: https://docs.rs/rust-wire-axum
//! [`rust-wire-laravel`]: https://docs.rs/rust-wire-laravel
//!
//! # Components
//!
//! ```
//! use rust_wire::testing::ComponentTester;
//! use rust_wire::{Component, ComponentContext};
//! use serde::{Deserialize, Serialize};
//! use serde_json::json;
//!
//! #[derive(Default, Serialize, Deserialize, Component)]
//! #[rw(title = "Counter", inline = r#"<div>
//!     <output>{{ self.count }}</output> <small>doubled {{ self.doubled() }}</small>
//!     <button rw:click="increment">+{{ self.step }}</button>
//!     <button rw:click="add(10)">+10</button>
//!     <input rw:model.live="label"> @error("label")<em>{{ message }}</em>@enderror
//!     <button rw:click="save">Save</button>
//! </div>"#)]
//! pub struct Counter {
//!     #[url] pub count: i64,       // mirrored in ?count=
//!     #[locked] pub step: i64,     // the browser never changes it
//!     pub label: String,
//! }
//!
//! #[rust_wire::actions]
//! impl Counter {
//!     pub fn mount(&mut self, step: Option<i64>) { self.step = step.unwrap_or(1); }
//!     pub fn increment(&mut self) { self.count += self.step; }
//!     pub fn add(&mut self, by: i64) { self.count += by; }
//!     pub fn save(&mut self, context: &mut ComponentContext) {
//!         if self.label.is_empty() {
//!             context.add_error("label", "Give it a name.");
//!             return;
//!         }
//!         context.dispatch("saved", (self.count,));
//!         context.redirect("/done");
//!     }
//!     pub fn updated_label(&mut self) { self.label = self.label.chars().take(40).collect(); }
//!     fn doubled(&self) -> i64 { self.count * 2 } // not `pub`: the browser cannot call it
//! }
//!
//! # #[tokio::main]
//! # async fn main() {
//! // `ComponentTester` runs a component without HTTP.
//! let mut counter = ComponentTester::<Counter>::mount_component(json!({ "step": 2 })).await;
//! counter.call_action("increment", json!([])).await;
//! assert_eq!(counter.get_state()["count"], 2);
//! assert!(counter.get_html().contains(">2</output>"));
//! # }
//! ```
//!
//! # Templates
//!
//! A view is a `.rw` file, by default `views/<kebab-name>.rw` (relative to `Cargo.toml`), compiled
//! with the program: every expression is Rust, evaluated inside a method of the component. It needs
//! exactly one root element.
//!
//! | Syntax | Meaning |
//! |---|---|
//! | `{{ expression }}` | `Display` output with HTML escaped |
//! | `{!! expression !!}` | output without escaping (trusted content only) |
//! | `{{-- text --}}` | comment, generates nothing |
//! | `@if(c)` `@elseif(c)` `@else` `@endif` | condition; `c` may be `let Some(user) = &self.user` |
//! | `@foreach(item in iterator)` `@endforeach` | `for` loop |
//! | `@error("field")` ... `@enderror` | shown if the field has an error; `message` is inside |
//! | `@rw(Type, key = expression, name = expression)` | nested component |
//! | `@@` | a literal `@` |
//!
//! About `@rw`: without `key`, the key is `rw-0`, `rw-1`, ... by position in the template; inside
//! `@foreach` the `key` is required. The other pairs are parameters of the child's `mount` and only
//! count at mount time: a mounted child is not rendered again by its parent.
//!
//! Limits: directive arguments accept neither raw strings nor lifetimes, and an expression with `}}`
//! has to move into a method. `template!(fn render_layout(title: &str, body: &str), "views/layout.rw")`
//! generates a plain function from a `.rw`, useful for the layout
//! (`#[rw(layout = crate::render_layout)]`).
//!
//! Attributes read by the browser:
//!
//! - `rw:click`, `rw:submit`, `rw:input`, `rw:change`, `rw:keydown`, `rw:keyup`, `rw:focus`,
//!   `rw:blur`: call an action, as in `rw:click="add(10)"` (arguments are JSON literals; for a value
//!   from the state use `{{ rust_wire::HtmlEscaper::encode_json(&self.id) }}`). Modifiers:
//!   `.prevent`, `.stop`, `.self`, `.enter`, `.escape`, `.space`, `.tab`.
//! - `rw:model="field"`: goes with the next request; `.live` sends 150 ms after typing, `.blur`
//!   sends on `change`. The client fills the value when the page loads. What is typed while a request
//!   is in flight is not overwritten by the response.
//! - `rw:key`: identifies a list item between renders.
//! - `rw:loading` (shown during the request), `rw:loading.class="a b"` and
//!   `rw:loading.attr="disabled"` (the latter only for requests that call an action or event).
//! - `rw:ignore`: the element's content is no longer changed.
//!
//! # Actions
//!
//! Inside `#[rust_wire::actions] impl`, every `pub` method with `self` can be called by the browser,
//! `async` or not. **Treat the arguments as untrusted input.**
//!
//! - Return type: `()` or `Result<(), E>`; any error with `Display` works with `?` and becomes an
//!   [`ApplicationError`] (500). Other return types do not compile.
//! - A `&mut ComponentContext` parameter is injected ([`ComponentContext`]: errors, events, redirect,
//!   `skip_render`, the host's request); the others come from the call, with strings converted
//!   (`"5"` fits an `i64`, `""` an `Option`).
//! - Reserved names: `mount([context,] parameters...)`, `updated([context,] path: &str)` and
//!   `updated_<field>([context])`.
//! - `#[on("event")]` makes the action a listener of what another component sends with
//!   [`ComponentContext::dispatch`]. The browser also gets each event as a `CustomEvent` on `window`.
//! - Mount parameters (from the route, or from `@rw`) are assigned to the fields of the same name and
//!   then offered to `mount`. `#[url]` fields are filled from the query string **after** `mount`, on
//!   the page's GET. `#[url(alias = "q")]` changes the key.
//!
//! Derive attributes: `view`, `inline`, `name`, `title`, `layout`. Fields cannot use
//! `serde(rename)`, `rename_all` or `flatten`.
//!
//! # Security model
//!
//! - The state is visible in the browser: the snapshot is **signed** (HMAC-SHA256), not encrypted.
//!   Keep no secrets in component fields.
//! - Tampered state is refused (419). `#[locked]` fields cannot be changed (403); all others can, so
//!   validate them.
//! - The snapshot is bound to the page's host, path and query, and an update is a POST to that same
//!   URL: the route's middleware (authentication, authorization) protects the page **and** the
//!   actions.
//! - CSRF, without needing a session: the POST requires the `X-RW` header, and `Sec-Fetch-Site` and
//!   `Origin`, when present, must be same-origin (403). A proxy has to preserve `Host`.
//! - Size and count per request are limited (413, see [`RequestLimits`]).
#![warn(missing_docs)]

mod assets;
mod component;
mod engine;
mod error;
mod http;
mod security;
mod state;
pub mod testing;
mod view;

pub use assets::ClientAssets;
pub use component::{ActionArguments, Actions, BoxFuture, Component, ComponentContext, DispatchedEvent, UpdateHandler};
pub use engine::{ComponentUpdate, PageRenderer, UpdateProcessor, UpdatedComponent};
pub use error::{
    ApplicationError, ComponentError, ConfigurationError, Errors, RequestError, Result, SecurityError, WireError,
};
pub use http::{WireRequest, WireResponse};
pub use rust_wire_macros::{Component, actions, template};
pub use security::RequestLimits;
pub use view::{HtmlEscaper, ViewRenderer};

/// What the macros' output needs.
#[doc(hidden)]
pub mod __private {
    pub use serde_json;
}
