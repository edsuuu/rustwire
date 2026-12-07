use std::ops::ControlFlow;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::security::CrossSiteGuard;
use crate::state::{PropertyUpdater, QueryString, Snapshot, SnapshotMemo};
use crate::view::HtmlDocument;
use crate::{ActionArguments, Actions, BoxFuture, Component, ComponentContext, ComponentError, DispatchedEvent};
use crate::{RequestError, RequestLimits, Result, SecurityError, UpdateHandler, ViewRenderer};
use crate::{WireRequest, WireResponse};

/// `{"m": method, "a": args}` or `{"e": event, "a": args}`.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ActionCall {
    #[serde(rename = "m")]
    pub method: Option<String>,
    #[serde(rename = "e")]
    pub event: Option<String>,
    #[serde(default, rename = "a")]
    pub arguments: Value,
}

/// One verified component of an update request.
pub struct ComponentUpdate {
    pub(crate) request: Arc<WireRequest>,
    pub(crate) state: Map<String, Value>,
    pub(crate) memo: SnapshotMemo,
    pub(crate) updates: Vec<(String, Value)>,
    pub(crate) calls: Vec<ActionCall>,
}

/// One component object of the update response.
#[derive(Debug, Serialize)]
pub struct UpdatedComponent {
    pub(crate) snapshot: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) html: Option<String>,
    #[serde(rename = "dispatch", skip_serializing_if = "Vec::is_empty")]
    pub(crate) dispatched_events: Vec<DispatchedEvent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) query: Option<Map<String, Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) redirect: Option<String>,
}

#[derive(Deserialize)]
struct UpdatePayload {
    #[serde(rename = "v")]
    version: u8,
    components: Vec<ComponentPayload>,
}

#[derive(Deserialize)]
struct ComponentPayload {
    snapshot: String,
    #[serde(default)]
    updates: Vec<(String, Value)>,
    #[serde(default)]
    calls: Vec<ActionCall>,
}

/// The update POST.
pub struct UpdateProcessor;

impl UpdateProcessor {
    /// Updates components of the page of `ComponentType`.
    pub async fn process_update<ComponentType: Component>(request: WireRequest, body: &[u8]) -> Result<WireResponse> {
        RequestLimits::check_body_size(body)?;
        CrossSiteGuard::check_same_origin(&request)?;
        let payload = Self::parse_payload(body)?;

        // Everything is checked before any component runs.
        let request = Arc::new(request);
        let components = payload
            .components
            .into_iter()
            .map(|component| Self::verify_component::<ComponentType>(&request, component))
            .collect::<Result<Vec<(UpdateHandler, ComponentUpdate)>>>()?;

        let mut responses = Vec::with_capacity(components.len());
        for (run_update, update) in components {
            responses.push(run_update(update).await?);
        }
        Ok(WireResponse::Json(json!({ "components": responses }).to_string()))
    }

    /// The [`UpdateHandler`] of `ComponentType`.
    pub fn run_boxed_update<ComponentType: Component>(
        update: ComponentUpdate,
    ) -> BoxFuture<'static, Result<UpdatedComponent>> {
        Box::pin(Self::run_update::<ComponentType>(update))
    }

    fn parse_payload(body: &[u8]) -> Result<UpdatePayload> {
        let payload: UpdatePayload = serde_json::from_slice(body).map_err(|_| RequestError::MalformedPayload)?;
        if payload.version != 1 || payload.components.is_empty() {
            return Err(RequestError::MalformedPayload.into());
        }
        let sizes = payload.components.iter().map(|component| (component.updates.len(), component.calls.len()));
        RequestLimits::check_update_counts(payload.components.len(), sizes)?;
        let mut calls = payload.components.iter().flat_map(|component| &component.calls);
        if calls.any(|call| call.method.is_some() == call.event.is_some()) {
            return Err(RequestError::MalformedPayload.into());
        }
        Ok(payload)
    }

    fn verify_component<ComponentType: Component>(
        request: &Arc<WireRequest>,
        payload: ComponentPayload,
    ) -> Result<(UpdateHandler, ComponentUpdate)> {
        let Snapshot { state, memo } =
            Snapshot::decode_signed(&request.signing_key, &payload.snapshot).ok_or(SecurityError::TamperedSnapshot)?;
        // Only the route that rendered a component may update it, or a looser route's middleware would apply.
        if memo.host != request.host || memo.path != request.build_page_url() {
            return Err(SecurityError::SnapshotFromAnotherPage.into());
        }
        let run_update = ComponentType::find_update_handler(&memo.name, RequestLimits::MAXIMUM_NESTING)
            .ok_or_else(|| ComponentError::UnknownComponent { component: memo.name.clone() })?;
        let ComponentPayload { updates, calls, .. } = payload;
        Ok((run_update, ComponentUpdate { request: request.clone(), state, memo, updates, calls }))
    }

    async fn run_update<ComponentType: Component>(update: ComponentUpdate) -> Result<UpdatedComponent> {
        let ComponentUpdate { request, state, mut memo, updates, calls } = update;
        let mut state = Value::Object(state);
        // ponytail: the whole state is deserialized once per update; patch in place if states get big
        let mut component = ComponentType::deserialize(&state).map_err(|_| SecurityError::OutdatedSnapshot)?;

        let mut paths = Vec::with_capacity(updates.len());
        for (path, value) in updates {
            component = PropertyUpdater::update_property(&mut state, &path, value)?;
            paths.push(path);
        }

        let errors = std::mem::take(&mut memo.errors);
        let mut context = ComponentContext::new(memo.id.clone(), request.host_request.clone(), errors);
        for path in &paths {
            let outcome = Actions::run_updated_hooks(&mut component, &mut context, path).await;
            context.absorb_validation_failure(outcome)?;
        }

        for call in calls {
            Self::run_call(&mut component, &mut context, call).await?;
        }

        let mut html = None;
        if !context.skips_render && context.redirect.is_none() {
            let previous = std::mem::take(&mut memo.children);
            let errors = context.errors.clone();
            // ponytail: the nesting depth restarts at 0 for an updated child; snapshots could carry it
            match ViewRenderer::render_view(&component, &request, errors, previous, 0).await? {
                ControlFlow::Continue((rendered, children)) => {
                    memo.children = children;
                    let attributes = HtmlDocument::build_root_attributes::<ComponentType>(&memo.id);
                    html = Some(HtmlDocument::add_root_attributes::<ComponentType>(&rendered, &attributes)?.0);
                }
                ControlFlow::Break(url) => context.redirect = Some(url),
            }
        }

        let query = QueryString::build_url_values(&component)?;
        memo.errors = context.errors;
        Ok(UpdatedComponent {
            snapshot: Snapshot::sign_component(&request.signing_key, &component, &memo)?,
            html,
            dispatched_events: context.dispatched_events,
            query,
            redirect: context.redirect,
        })
    }

    /// Runs one action, or every listener of one event.
    async fn run_call<ComponentType: Component>(
        component: &mut ComponentType,
        context: &mut ComponentContext,
        call: ActionCall,
    ) -> Result {
        let methods: Vec<&str> = match (&call.method, &call.event) {
            (Some(method), _) => vec![method.as_str()],
            (None, event) => ComponentType::LISTENERS
                .iter()
                .filter(|(name, _)| event.as_deref() == Some(*name))
                .map(|(_, method)| *method)
                .collect(),
        };
        if methods.is_empty() {
            return Err(ComponentError::UnknownListener { event: call.event.unwrap_or_default() }.into());
        }
        for method in methods {
            let arguments = ActionArguments::new(call.arguments.clone());
            match Actions::call_action(component, context, method, arguments).await {
                Ok(true) => {}
                Ok(false) => return Err(ComponentError::UnknownAction { action: method.to_owned() }.into()),
                Err(error) => context.absorb_validation_failure(Err(error))?,
            }
        }
        Ok(())
    }
}
