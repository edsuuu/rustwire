//! Demo do rust-wire com axum:
//! `RW_KEY=<32+ caracteres> cargo run -p rust-wire --example demo`

use axum::extract::Request;
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use rust_wire::axum::{assets, init, page};
use rust_wire::{Component, Ctx};
use serde::{Deserialize, Serialize};

rust_wire::template!(pub fn layout(title: &str, body: &str), "examples/demo/views/layout.rw");

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(view = "examples/demo/views/home.rw", title = "Home", layout = crate::layout)]
struct Home {}

#[rust_wire::actions]
impl Home {}

/// Nested twice on the home page. No `#[url]`: both would read the same query key.
#[derive(Default, Serialize, Deserialize, Component)]
#[rw(view = "examples/demo/views/tally.rw")]
struct Tally {
    #[locked]
    name: String,
    count: i64,
}

#[rust_wire::actions]
impl Tally {
    pub fn increment(&mut self) {
        self.count = self.count.saturating_add(1);
    }
}

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(view = "examples/demo/views/counter.rw", title = "Counter", layout = crate::layout)]
struct Counter {
    #[url]
    count: i64,
    #[locked]
    step: i64,
    label: String,
}

#[rust_wire::actions]
impl Counter {
    pub fn mount(&mut self, step: Option<i64>) {
        self.step = step.unwrap_or(1);
    }

    pub fn increment(&mut self) {
        self.add(self.step);
    }

    pub fn add(&mut self, by: i64) {
        self.count = self.count.saturating_add(by);
    }

    pub fn updated_label(&mut self) {
        self.label = self.label.chars().take(40).collect();
    }

    fn doubled(&self) -> i64 {
        self.count.saturating_mul(2)
    }
}

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(view = "examples/demo/views/contact.rw", title = "Contact", layout = crate::layout)]
struct Contact {
    name: String,
    email: String,
    message: String,
    sent: bool,
}

#[rust_wire::actions]
impl Contact {
    pub fn updated_email(&mut self, cx: &mut Ctx) {
        let mut errors = cx.errors().clone();
        errors.remove("email");
        cx.set_errors(errors);
        self.check_email(cx);
    }

    pub fn send(&mut self, cx: &mut Ctx) {
        self.sent = false;
        cx.clear_errors();
        if self.name.trim().is_empty() {
            cx.add_error("name", "The name is required.");
        }
        self.check_email(cx);
        if self.message.trim().is_empty() {
            cx.add_error("message", "The message is required.");
        }
        if !cx.has_errors() {
            *self = Self { sent: true, ..Self::default() };
        }
    }

    fn check_email(&self, cx: &mut Ctx) {
        if !self.email.contains('@') {
            cx.add_error("email", "A valid email is required.");
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Todo {
    id: u64,
    title: String,
}

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(view = "examples/demo/views/todo-list.rw", title = "Todos", layout = crate::layout)]
struct TodoList {
    todos: Vec<Todo>,
    next_id: u64,
}

#[rust_wire::actions]
impl TodoList {
    #[on("todo-added")]
    pub fn add(&mut self, title: String) {
        self.next_id += 1;
        self.todos.push(Todo { id: self.next_id, title });
    }

    pub fn remove(&mut self, id: u64) {
        self.todos.retain(|todo| todo.id != id);
    }
}

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(view = "examples/demo/views/todo-form.rw")]
struct TodoForm {
    title: String,
}

#[rust_wire::actions]
impl TodoForm {
    pub fn save(&mut self, cx: &mut Ctx) {
        cx.clear_errors();
        let title = std::mem::take(&mut self.title);
        if title.trim().is_empty() {
            cx.add_error("title", "Write something first.");
            return;
        }
        cx.dispatch("todo-added", (title.trim(),));
    }
}

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(view = "examples/demo/views/admin.rw", title = "Admin", layout = crate::layout)]
struct Admin {}

#[rust_wire::actions]
impl Admin {
    pub fn publish(&mut self, cx: &mut Ctx) {
        cx.redirect("/");
    }
}

// Demo only: anyone can forge this cookie. A real app checks a signed session here.
const COOKIE: &str = "demo_admin=1";

async fn require_login(request: Request, next: Next) -> Response {
    let cookies = request.headers().get(header::COOKIE).and_then(|value| value.to_str().ok());
    if cookies.is_some_and(|cookies| cookies.split(';').any(|cookie| cookie.trim() == COOKIE)) {
        next.run(request).await
    } else {
        (StatusCode::UNAUTHORIZED, "Visit /login first.").into_response()
    }
}

async fn login() -> impl IntoResponse {
    ([(header::SET_COOKIE, format!("{COOKIE}; Path=/; HttpOnly; SameSite=Lax"))], Redirect::to("/admin"))
}

#[tokio::main]
async fn main() {
    init(std::env::var("RW_KEY").expect("set RW_KEY to at least 32 characters").as_bytes());

    // `route_layer` guards the page AND its updates, which are posted to the same URL.
    let admin = axum::Router::new().route("/admin", page::<Admin>()).route_layer(middleware::from_fn(require_login));
    let app = axum::Router::new()
        .route("/", page::<Home>())
        .route("/counter/{step}", page::<Counter>())
        .route("/contact", page::<Contact>())
        .route("/todos", page::<TodoList>())
        .route("/login", get(login))
        .merge(admin)
        .merge(assets());

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await.expect("port 3000 is free");
    println!("http://127.0.0.1:3000");
    axum::serve(listener, app).await.expect("serving");
}
