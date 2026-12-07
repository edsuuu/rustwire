//! The axum 0.8 adapter of `rust-wire`.
//!
//! > **ALPHA: experimental, do not use in production.**
//!
//! [`AxumAdapter::initialize`] sets the key once, [`AxumAdapter::create_page_route`] serves GET and
//! POST of a component and [`AxumAdapter::create_asset_router`] serves the client. A `route_layer`
//! on the route protects both the page and its updates. To read authentication data in an action:
//! `context.get_host_request::<axum::http::request::Parts>().extensions`. Application state arrives
//! the same way, with an `Extension` layer.
//!
//! ```toml
//! [dependencies]
//! rust-wire = "=0.2.0-alpha.1"
//! rust-wire-axum = "=0.2.0-alpha.1"
//! axum = "0.8"
//! serde = { version = "1", features = ["derive"] }
//! tokio = { version = "1", features = ["macros", "rt-multi-thread", "net"] }
//! ```
//!
//! ```no_run
//! use rust_wire::Component;
//! use rust_wire_axum::AxumAdapter;
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Default, Serialize, Deserialize, Component)]
//! #[rw(inline = r#"<button rw:click="increment">{{ self.count }}</button>"#)]
//! struct Counter {
//!     count: i64,
//! }
//!
//! #[rust_wire::actions]
//! impl Counter {
//!     pub fn increment(&mut self) {
//!         self.count += 1;
//!     }
//! }
//!
//! #[tokio::main]
//! async fn main() {
//!     AxumAdapter::initialize(std::env::var("RW_KEY").expect("RW_KEY").as_bytes()); // 32 bytes or more
//!     let router = axum::Router::new()
//!         .route("/counter", AxumAdapter::create_page_route::<Counter>()) // GET renders, POST updates
//!         .merge(AxumAdapter::create_asset_router()); // GET /_rw/<version>/<file>
//!     let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await.unwrap();
//!     axum::serve(listener, router).await.unwrap();
//! }
//! ```
#![warn(missing_docs)]

mod axum_adapter;
mod csrf_token;

pub use axum_adapter::AxumAdapter;
pub use csrf_token::CsrfToken;
