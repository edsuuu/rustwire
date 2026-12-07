//! Drive a component without HTTP.

use std::marker::PhantomData;

use serde_json::Value;

use crate::{Component, Dispatch, Errors};

/// A mounted component under test. Every method that runs a request panics when the request fails.
pub struct Tester<C: Component> {
    component: PhantomData<C>,
}

impl<C: Component> Tester<C> {
    /// Mounts `C` with `params` (a JSON object or `null`).
    pub async fn mount(params: Value) -> Self {
        todo!()
    }

    /// Calls an action with a JSON array of arguments.
    pub async fn call(&mut self, method: &str, args: Value) {
        todo!()
    }

    /// Updates a property, as `rw:model` does.
    pub async fn set(&mut self, path: &str, value: Value) {
        todo!()
    }

    /// The current state.
    pub fn state(&self) -> &Value {
        todo!()
    }

    /// The last rendered HTML.
    pub fn html(&self) -> &str {
        todo!()
    }

    /// The error bag.
    pub fn errors(&self) -> &Errors {
        todo!()
    }

    /// Where the last request redirects to.
    pub fn redirect(&self) -> Option<&str> {
        todo!()
    }

    /// Events dispatched by the last request.
    pub fn dispatched(&self) -> &[Dispatch] {
        todo!()
    }
}
