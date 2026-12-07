use std::collections::BTreeMap;
use std::ops::ControlFlow;
use std::sync::Arc;

use serde_json::Value;

use crate::engine::ComponentMounter;
use crate::{BoxFuture, Component, Errors, Result, WireRequest};

/// `tag name, component id` of each nested component, by key.
pub(crate) type Children = BTreeMap<String, (String, String)>;

/// The state of one component's render.
pub struct ViewRenderer {
    pub(crate) request: Arc<WireRequest>,
    errors: Errors,
    /// Children of the previous render: these are emitted as stubs.
    pub(crate) previous: Children,
    /// Children of this render, signed into the next snapshot.
    pub(crate) children: Children,
    /// How deep this component is nested; the page's root is 0.
    pub(crate) depth: u8,
    /// Where a nested component redirected to while mounting.
    pub(crate) redirect: Option<String>,
}

impl ViewRenderer {
    /// Renders the view. `Break` carries the URL a nested component redirected to.
    pub(crate) async fn render_view<ComponentType: Component>(
        component: &ComponentType,
        request: &Arc<WireRequest>,
        errors: Errors,
        previous: Children,
        depth: u8,
    ) -> Result<ControlFlow<String, (String, Children)>> {
        let mut renderer =
            Self { request: request.clone(), errors, previous, children: Children::new(), depth, redirect: None };
        let mut html = String::new();
        let outcome = component.render(&mut renderer, &mut html).await;
        if let Some(url) = renderer.redirect {
            return Ok(ControlFlow::Break(url));
        }
        outcome?;
        Ok(ControlFlow::Continue((html, renderer.children)))
    }

    /// The first error message of `field`.
    pub fn get_error(&self, field: &str) -> Option<&str> {
        self.errors.get(field)?.first().map(String::as_str)
    }

    /// Renders the child component under `key`.
    pub fn render_child<'render, ComponentType: Component>(
        &'render mut self,
        output: &'render mut String,
        key: String,
        parameters: Value,
    ) -> BoxFuture<'render, Result> {
        ComponentMounter::mount_child::<ComponentType>(self, output, key, parameters)
    }
}
