use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::ops::ControlFlow;
use std::sync::Arc;

use serde_json::{Map, Value};

use crate::state::{PropertyUpdater, QueryString, Snapshot, SnapshotMemo};
use crate::view::{Children, HtmlDocument};
use crate::{ActionArguments, Actions, BoxFuture, Component, ComponentContext, ConfigurationError, Errors};
use crate::{HtmlEscaper, RequestLimits, Result, ViewRenderer, WireError, WireRequest};

/// A freshly mounted component.
pub(crate) struct MountedComponent {
    pub html: String,
    pub id: String,
    pub tag: String,
    pub signed_snapshot: String,
    pub redirect: Option<String>,
}

pub(crate) struct ComponentMounter;

impl ComponentMounter {
    /// Mounts a component. `Break` carries the URL a nested component redirected to from its `mount`.
    pub(crate) async fn mount_component<ComponentType: Component>(
        request: &Arc<WireRequest>,
        parameters: Map<String, Value>,
        depth: u8,
    ) -> Result<ControlFlow<String, MountedComponent>> {
        let id = format!("{:016x}", RandomState::new().hash_one(0u8));
        let mut component = ComponentType::default();
        let mut state = Value::Object(PropertyUpdater::read_state(&component)?);
        for (name, value) in &parameters {
            if state.get(name).is_some() {
                component = PropertyUpdater::assign_property(&mut state, name, value.clone())?;
            }
        }

        let mut context = ComponentContext::new(id.clone(), request.host_request.clone(), Errors::new());
        let arguments = ActionArguments::new(Value::Object(parameters));
        let outcome = Actions::mount_component(&mut component, &mut context, arguments).await;
        context.absorb_validation_failure(outcome)?;

        // Only an update is marked, and only the page GET has a query string meant for the components.
        if !request.has_wire_header && !ComponentType::URL.is_empty() {
            component = QueryString::fill_url_properties(component, &request.query)?;
        }

        let (rendered, children) = if context.redirect.is_some() {
            ("<div></div>".to_owned(), Children::new())
        } else {
            let errors = context.errors.clone();
            match ViewRenderer::render_view(&component, request, errors, Children::new(), depth).await? {
                ControlFlow::Continue(view) => view,
                ControlFlow::Break(url) => return Ok(ControlFlow::Break(url)),
            }
        };

        let memo = SnapshotMemo {
            id: id.clone(),
            name: ComponentType::NAME.to_owned(),
            host: request.host.clone(),
            path: request.build_page_url(),
            children,
            errors: context.errors,
        };
        let signed_snapshot = Snapshot::sign_component(&request.signing_key, &component, &memo)?;
        let attributes = format!(
            "{} rw:snapshot=\"{}\"",
            HtmlDocument::build_root_attributes::<ComponentType>(&id),
            HtmlEscaper::escape_text(&signed_snapshot)
        );
        let (html, tag) = HtmlDocument::add_root_attributes::<ComponentType>(&rendered, &attributes)?;

        Ok(ControlFlow::Continue(MountedComponent { html, id, tag, signed_snapshot, redirect: context.redirect }))
    }

    /// A known key becomes a stub, a new one mounts in place.
    pub(crate) fn mount_child<'render, ComponentType: Component>(
        renderer: &'render mut ViewRenderer,
        output: &'render mut String,
        key: String,
        parameters: Value,
    ) -> BoxFuture<'render, Result> {
        Box::pin(async move {
            if renderer.children.contains_key(&key) {
                return Err(ConfigurationError::DuplicateChildKey { key }.into());
            }
            // The previous children come from the signed snapshot, so they are safe to emit.
            // ponytail: a key reused for another component type keeps the old one; keys should name the type
            if let Some((tag, id)) = renderer.previous.get(&key) {
                output.push_str(&format!("<{tag} rw:id=\"{id}\" rw:stub></{tag}>"));
                let entry = (tag.clone(), id.clone());
                renderer.children.insert(key, entry);
                return Ok(());
            }

            let depth = renderer.depth + 1;
            if depth >= RequestLimits::MAXIMUM_NESTING {
                return Err(ConfigurationError::NestingTooDeep.into());
            }
            let parameters = match parameters {
                Value::Object(parameters) => parameters,
                Value::Null => Map::new(),
                _ => return Err(ConfigurationError::UnnamedChildParameter.into()),
            };
            let url = match Self::mount_component::<ComponentType>(&renderer.request, parameters, depth).await? {
                ControlFlow::Break(url) => url,
                ControlFlow::Continue(mounted) => match mounted.redirect {
                    Some(url) => url,
                    None => {
                        output.push_str(&mounted.html);
                        renderer.children.insert(key, (mounted.tag, mounted.id));
                        return Ok(());
                    }
                },
            };
            // A child that redirects from `mount` has to get out of the parent's view: the URL stays
            // in the renderer and this error only unwinds the view.
            renderer.redirect = Some(url);
            Err(WireError::from("redirect"))
        })
    }
}
