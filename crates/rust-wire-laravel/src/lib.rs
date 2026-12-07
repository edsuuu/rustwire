//! The laravel-rust 0.2 adapter of `rust-wire`.
//!
//! > **ALPHA: experimental, do not use in production.**
//!
//! There is no initialization: the signing key is `APP_KEY`, and the session's CSRF token is sent
//! automatically (the framework's middleware also runs). The client files are served at
//! `/vendor/rust-wire`, and the application has to be at the domain's root. In an action,
//! `context.get_host_request::<laravel::http::Request>()` returns the request, and `?` works with
//! `laravel::Result`. Errors that are not validation go back to the framework (error pages and
//! status).
//!
//! ```no_run
//! use laravel::validation::Validate;
//! use laravel::{Application, routing::Router};
//! use rust_wire::{Component, ComponentContext, Result};
//! use rust_wire_laravel::{ComponentHandler, ComponentRoutes, ComponentValidator, Provider};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Default, Serialize, Deserialize, Validate, Component)]
//! #[rw(inline = r#"<form rw:submit="send"><input rw:model="email">
//!     @error("email")<p>{{ message }}</p>@enderror<button>Send</button></form>"#)]
//! struct Contact {
//!     #[validate(required, email)]
//!     email: String,
//! }
//!
//! #[rust_wire::actions]
//! impl Contact {
//!     pub async fn send(&mut self, context: &mut ComponentContext) -> Result {
//!         ComponentValidator::validate_component(context, &*self).await?; // fills the errors and stops
//!         self.email.clear();
//!         Ok(())
//!     }
//! }
//!
//! fn register_web_routes(route: &mut Router) {
//!     // GET and POST, with the `web` middleware
//!     route.register_component_route("/contact", ComponentHandler::handle_component::<Contact>);
//! }
//!
//! fn main() -> std::process::ExitCode {
//!     Application::configure()
//!         .with_providers(|providers| {
//!             providers.add(Provider);
//!         })
//!         .with_routing(|routing, _| {
//!             routing.web(register_web_routes);
//!         })
//!         .run()
//! }
//! ```
#![warn(missing_docs)]

mod component_handler;
mod component_routes;
mod component_validator;
mod provider;

pub use component_handler::ComponentHandler;
pub use component_routes::ComponentRoutes;
pub use component_validator::ComponentValidator;
pub use provider::Provider;
