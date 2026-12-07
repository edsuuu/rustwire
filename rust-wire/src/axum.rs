//! The axum adapter.

use ::axum::Router;
use ::axum::response::{IntoResponse, Response};
use ::axum::routing::MethodRouter;

use crate::{Component, Error};

/// A host's own CSRF token, inserted as a request extension.
#[derive(Debug, Clone)]
pub struct CsrfToken(pub String);

/// Sets the signing key, once.
///
/// # Panics
///
/// Panics when the key is shorter than 32 bytes or on a second call.
pub fn init(key: &[u8]) {
    todo!()
}

/// GET renders `C`, POST updates it. With router state: `page::<C>().with_state(())`.
pub fn page<C: Component>() -> MethodRouter {
    todo!()
}

/// `GET /_rw/{version}/{file}`.
pub fn assets<S: Clone + Send + Sync + 'static>() -> Router<S> {
    todo!()
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        todo!()
    }
}
