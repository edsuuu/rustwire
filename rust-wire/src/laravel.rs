//! The laravel-rust adapter.

use std::collections::HashMap;

use ::laravel::container::Registrar;
use ::laravel::foundation::ServiceProvider;
use ::laravel::http::{Request, Response};
use ::laravel::routing::{Handler, Params, Route, Router};
use ::laravel::validation::Validate;

use crate::{Component, Ctx, Result};

/// Serves the client assets.
pub struct Provider;

impl ServiceProvider for Provider {
    fn register(&self, app: &mut Registrar) {
        todo!()
    }
}

/// `route.rw(uri, rust_wire::laravel::page::<C>)`.
pub trait Routes {
    /// Registers GET and POST.
    fn rw<H, T>(&mut self, uri: &str, handler: H) -> &mut Route
    where
        H: Handler<T>,
        T: 'static;
}

impl Routes for Router {
    fn rw<H, T>(&mut self, uri: &str, handler: H) -> &mut Route
    where
        H: Handler<T>,
        T: 'static,
    {
        todo!()
    }
}

/// The handler of a component's page and updates.
pub async fn page<C: Component>(
    params: Params<HashMap<String, String>>,
    request: Request,
) -> ::laravel::Result<Response> {
    todo!()
}

/// Fills the error bag from `#[derive(Validate)]` and stops the action when invalid.
pub async fn validate<T: Validate + Sync>(cx: &mut Ctx, component: &T) -> Result {
    todo!()
}

/// [`validate`] for one field.
pub async fn validate_only<T: Validate + Sync>(cx: &mut Ctx, component: &T, field: &str) -> Result {
    todo!()
}
