# rust-wire

[Português (Brasil)](README.pt-BR.md)

> **ALPHA — experimental, do not use in production.** The API and the wire protocol may change in
> any release.

Server-rendered reactive components for Rust web apps.

A component's state travels in a signed *snapshot* inside the page. The browser sends changes to the
page's own URL, the server renders again and a WASM client (already embedded in the crate) applies
the difference to the DOM. You write no JavaScript.

Requires Rust 1.99 or newer.

| Crate | What it is |
| --- | --- |
| `rust-wire` | Components, engine, security, errors, testing. Knows no web framework. |
| `rust-wire-axum` | axum 0.8 adapter |
| `rust-wire-laravel` | laravel-rust 0.2 adapter |
| `rust-wire-macros` | The macros, used through `rust-wire` |

## Quick start (axum)

> While the crates are not on crates.io, use
> `{ git = "https://github.com/edsuuu/rustwire" }` instead of the version.

```toml
[dependencies]
rust-wire = "=0.2.0-alpha.1"
rust-wire-axum = "=0.2.0-alpha.1"
axum = "0.8"
serde = { version = "1", features = ["derive"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread", "net"] }
```

`views/counter.rw`:

```html
<div>
    <output>{{ self.count }}</output> <small>doubled {{ self.calculate_doubled() }}</small>
    <button rw:click="increment">+{{ self.step }}</button>
    <button rw:click="add(10)">+10</button>
    <input rw:model.live="label"> @error("label")<em>{{ message }}</em>@enderror
    <button rw:click="save">Save</button>
</div>
```

`views/layout.rw` (the engine inserts the CSS before `</head>` and the script before `</body>`):

```html
<!doctype html><html><head><title>{{ title }}</title></head><body>{!! body !!}</body></html>
```

`src/main.rs`:

```rust
use rust_wire::{Component, ComponentContext};
use rust_wire_axum::AxumAdapter;
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(view = "views/counter.rw", title = "Counter", layout = crate::render_layout)]
pub struct Counter {
    #[url] pub count: i64,       // mirrored in ?count=
    #[locked] pub step: i64,     // the browser never changes it
    pub label: String,
}

#[rust_wire::actions]
impl Counter {
    pub fn mount(&mut self, step: Option<i64>) { self.step = step.unwrap_or(1); }
    pub fn increment(&mut self) { self.count += self.step; }
    pub fn add(&mut self, by: i64) { self.count += by; }
    pub fn save(&mut self, context: &mut ComponentContext) {
        if self.label.is_empty() {
            context.add_error("label", "Give it a name.");
            return;
        }
        context.dispatch("saved", (self.count,));
        context.redirect("/done");
    }
    pub fn updated_label(&mut self) { self.label = self.label.chars().take(40).collect(); }
    fn calculate_doubled(&self) -> i64 { self.count * 2 } // not `pub`: the browser cannot call it
}

rust_wire::template!(pub fn render_layout(title: &str, body: &str), "views/layout.rw");

#[tokio::main]
async fn main() {
    AxumAdapter::initialize(std::env::var("RW_KEY").expect("RW_KEY").as_bytes()); // 32 bytes or more
    let router = axum::Router::new()
        .route("/counter", AxumAdapter::create_page_route::<Counter>()) // GET renders, POST updates
        // .route_layer(your_authentication)  <- protects the page AND the updates
        .merge(AxumAdapter::create_asset_router());                     // on the root router
    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await.unwrap();
    axum::serve(listener, router).await.unwrap();
}
```

## laravel-rust

```toml
[dependencies]
rust-wire = "=0.2.0-alpha.1"
rust-wire-laravel = "=0.2.0-alpha.1"
laravel-rust = "0.2"
serde = { version = "1", features = ["derive"] }
```

Components are the same. Registration and validation change:

```rust
use laravel::validation::Validate;
use rust_wire::{Component, ComponentContext, Result};
use rust_wire_laravel::{ComponentHandler, ComponentRoutes, ComponentValidator};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize, Validate, Component)]
#[rw(title = "Contact")] // views/contact.rw
pub struct Contact {
    #[validate(required, email)]
    pub email: String,
}

#[rust_wire::actions]
impl Contact {
    pub async fn updated_email(&mut self, context: &mut ComponentContext) -> Result {
        ComponentValidator::validate_field(context, &*self, "email").await
    }

    pub async fn send(&mut self, context: &mut ComponentContext) -> Result {
        ComponentValidator::validate_component(context, &*self).await?; // fills the errors and stops
        self.email.clear();
        Ok(())
    }
}

// in the bootstrap: providers.add(rust_wire_laravel::Provider);  serves the client files
fn register_web_routes(route: &mut laravel::routing::Router) {
    // GET and POST, with the `web` middleware
    route.register_component_route("/contact", ComponentHandler::handle_component::<Contact>);
}
```

- There is no initialization: the signing key is `APP_KEY`, and the session's CSRF token is sent
  automatically.
- The client files are at `/vendor/rust-wire`; the application has to be at the domain's root.

## `.rw` templates

Compiled with the program; every expression is Rust (`self.field`, `self.method()`). A view has
exactly one root element. The default path is `views/<kebab-name>.rw`.

| Syntax | Meaning |
| --- | --- |
| `{{ expression }}` | output with HTML escaped |
| `{!! expression !!}` | output without escaping (trusted content only) |
| `{{-- text --}}` | comment |
| `@if(c)` `@elseif(c)` `@else` `@endif` | condition (`c` may be `let Some(user) = &self.user`) |
| `@foreach(item in iterator)` `@endforeach` | loop |
| `@error("field")` ... `@enderror` | shown if there is an error; `message` is inside |
| `@rw(Type, key = expression, name = expression)` | nested component |
| `@@` | literal `@` |

- Without `key`, `@rw` uses `rw-0`, `rw-1`, ...; inside `@foreach` the `key` is required.
- A child's parameters only count when it mounts.
- Directive arguments accept neither raw strings nor lifetimes; expressions with `}}` go into a method.

HTML attributes:

| Attribute | Effect |
| --- | --- |
| `rw:click` `rw:submit` `rw:input` `rw:change` `rw:keydown` `rw:keyup` `rw:focus` `rw:blur` | call an action: `rw:click="add(10)"` (JSON arguments). Modifiers: `.prevent` `.stop` `.self` `.enter` `.escape` `.space` `.tab` |
| `rw:model` / `.live` / `.blur` | binds a field: with the next request / 150 ms after typing / on `change` |
| `rw:key` | identifies a list item |
| `rw:loading` | visible during the request |
| `rw:loading.class="a b"` | classes during the request |
| `rw:loading.attr="disabled"` | attribute during requests that call an action or event |
| `rw:ignore` | the content is no longer changed |

The client fills the value of a `rw:model` field when the page loads. What is typed while a request is
in flight is not overwritten by the response.

## Actions

- Every `pub` method with `self` inside `#[rust_wire::actions]` can be called by the browser, `async`
  or not. **Arguments are untrusted input.**
- They return `()` or `Result<(), E>`; `?` works on any error with `Display`.
- `&mut ComponentContext` is injected: `add_error`, `dispatch`, `dispatch_to`, `redirect`,
  `skip_render`, `get_host_request`.
- Reserved: `mount`, `updated(path)`, `updated_<field>`.
- `#[on("event")]` listens to events of other components.
- Route or `@rw` parameters fill fields of the same name and go to `mount`. `#[url]` fields are filled
  from the query string **after** `mount`.
- Fields cannot use `serde(rename)`, `rename_all` or `flatten`.

## Errors

Every failure is a `WireError`: `Request`, `Security`, `Component`, `Configuration` or `Application`,
each with its HTTP status. Configuration and application messages never reach the browser (with
laravel's `APP_DEBUG` on, the framework's debug page shows them).

To refuse an action to a user who lacks permission, return a named error (HTTP 403):

```rust
return Err(SecurityError::Forbidden { reason: "Only administrators can publish.".into() }.into());
```

## Security

- The snapshot is **signed** (HMAC-SHA256), not encrypted: the browser can read the state. Keep no
  secrets in it.
- Tampered state: 419. `#[locked]` field: 403. All other fields can be changed, so validate them.
- The snapshot is bound to host, path and query, and updates go to the page's own URL: the route's
  middleware also protects the actions.
- CSRF without a session: `X-RW` is required; `Sec-Fetch-Site` and `Origin`, when present, must be
  same-origin. A proxy has to preserve `Host`. With axum, your own token can be handed over in the
  `rust_wire_axum::CsrfToken` extension.
- Size and count per request are limited (413).

## Testing

```rust
use rust_wire::testing::ComponentTester;
use serde_json::json;

let mut counter = ComponentTester::<Counter>::mount_component(json!({ "step": 2 })).await;
counter.call_action("increment", json!([])).await;
assert_eq!(counter.get_state()["count"], 2);
```

There are also `set_property`, `get_html`, `get_errors`, `get_redirect` and `get_dispatched_events`.

## Example apps

```sh
# axum: http://127.0.0.1:3000
RW_KEY=a-secret-key-with-at-least-32-characters cargo run -p axum-app

# laravel-rust: http://127.0.0.1:8000/counter and /contact
cd examples/laravel-app   # .env is read from the current folder
cp .env.example .env
cargo run -- key:generate
cargo run -- serve
```

## Development

The browser client lives in `crates/rust-wire-client/` and its build output is committed in
`crates/rust-wire/assets/`. After changing it, run `sh crates/rust-wire-client/build.sh` (needs the
`wasm32-unknown-unknown` target and the `wasm-bindgen-cli` version pinned in its `Cargo.toml`).

`crates/rust-wire-laravel/assets` is a symbolic link to those files; on Windows, clone with
`core.symlinks=true`. See [ARCHITECTURE.md](ARCHITECTURE.md).

## License

MIT.
