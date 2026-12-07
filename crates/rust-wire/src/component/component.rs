use std::future::Future;
use std::pin::Pin;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::view::HtmlDocument;
use crate::{Actions, ComponentUpdate, Result, UpdatedComponent, ViewRenderer};

/// A boxed future that can move between threads.
pub type BoxFuture<'future, Output> = Pin<Box<dyn Future<Output = Output> + Send + 'future>>;

/// The update entry point of one component type.
pub type UpdateHandler = fn(ComponentUpdate) -> BoxFuture<'static, Result<UpdatedComponent>>;

/// A component. Implemented by `#[derive(Component)]`.
pub trait Component: Actions + Default + Serialize + DeserializeOwned + Send + Sync + 'static {
    /// Name used in snapshots and by `dispatch_to`.
    const NAME: &'static str;
    /// Page title.
    const TITLE: &'static str = "";
    /// Fields the browser cannot change.
    const LOCKED: &'static [&'static str] = &[];
    /// `(field, key)` pairs mirrored in the query string.
    const URL: &'static [(&'static str, &'static str)] = &[];

    /// The document around a page component.
    fn wrap_in_layout(title: &str, body: &str) -> String {
        HtmlDocument::create_bare_document(title, body)
    }

    /// Writes the view at the end of `output`.
    fn render(&self, renderer: &mut ViewRenderer, output: &mut String) -> impl Future<Output = Result> + Send;

    /// The update handler of the component called `name`, if it is this one or one nested (at any
    /// level) in the view: a route only updates what it can render.
    fn find_update_handler(name: &str, depth: u8) -> Option<UpdateHandler>;
}
