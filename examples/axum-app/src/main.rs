//! rust-wire demo on axum:
//! `RW_KEY=<32+ characters> cargo run -p axum-app`

mod components;
mod demo_login;

use axum::middleware;
use axum::routing::get;
use rust_wire_axum::AxumAdapter;

use components::{Admin, Contact, Counter, Home, TodoList};
use demo_login::DemoLogin;

rust_wire::template!(pub fn render_layout(title: &str, body: &str), "views/layout.rw");

#[tokio::main]
async fn main() {
    AxumAdapter::initialize(std::env::var("RW_KEY").expect("set RW_KEY to at least 32 characters").as_bytes());

    // `route_layer` guards the page AND its updates, which are posted to the same URL.
    let admin = axum::Router::new()
        .route("/admin", AxumAdapter::create_page_route::<Admin>())
        .route_layer(middleware::from_fn(DemoLogin::require_login));
    let router = axum::Router::new()
        .route("/", AxumAdapter::create_page_route::<Home>())
        .route("/counter/{step}", AxumAdapter::create_page_route::<Counter>())
        .route("/contact", AxumAdapter::create_page_route::<Contact>())
        .route("/todos", AxumAdapter::create_page_route::<TodoList>())
        .route("/login", get(DemoLogin::log_in))
        .merge(admin)
        .merge(AxumAdapter::create_asset_router());

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await.expect("port 3000 is free");
    println!("http://127.0.0.1:3000");
    axum::serve(listener, router).await.expect("serving");
}
