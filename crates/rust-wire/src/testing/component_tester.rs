use std::marker::PhantomData;
use std::ops::ControlFlow;
use std::sync::Arc;

use serde_json::{Map, Value};

use crate::engine::{ActionCall, ComponentMounter};
use crate::state::{Snapshot, SnapshotMemo};
use crate::{Component, ComponentUpdate, DispatchedEvent, Errors, UpdateProcessor, WireError, WireRequest};

const KEY: [u8; 32] = [7; 32];

/// A mounted component under test. Every method that runs a request panics if it fails.
///
/// There is no HTTP request, so `context.get_host_request::<RequestType>()` panics for any type but `()`.
pub struct ComponentTester<ComponentType: Component> {
    component: PhantomData<ComponentType>,
    state: Value,
    memo: SnapshotMemo,
    html: String,
    redirect: Option<String>,
    dispatched_events: Vec<DispatchedEvent>,
}

impl<ComponentType: Component> ComponentTester<ComponentType> {
    /// Mounts the component with `parameters` (a JSON object or `null`).
    pub async fn mount_component(parameters: Value) -> Self {
        let parameters = match parameters {
            Value::Object(parameters) => parameters,
            Value::Null => Map::new(),
            other => panic!("mount parameters must be a JSON object, not {other}"),
        };
        let mut tester = Self {
            component: PhantomData,
            state: Value::Null,
            memo: SnapshotMemo::default(),
            html: String::new(),
            redirect: None,
            dispatched_events: Vec::new(),
        };
        let request = Self::build_request(false);
        match ComponentMounter::mount_component::<ComponentType>(&request, parameters, 0).await {
            Ok(ControlFlow::Continue(mounted)) => {
                tester.keep_snapshot(&mounted.signed_snapshot);
                tester.html = Self::remove_snapshots(&mounted.html);
                tester.redirect = mounted.redirect;
            }
            Ok(ControlFlow::Break(url)) => tester.redirect = Some(url),
            Err(error) => Self::fail_test(&error),
        }
        tester
    }

    /// Calls an action with a JSON array of arguments.
    pub async fn call_action(&mut self, method: &str, arguments: Value) {
        let call = ActionCall { method: Some(method.to_owned()), event: None, arguments };
        self.send_update(Vec::new(), vec![call]).await;
    }

    /// Changes a property, as `rw:model` does.
    pub async fn set_property(&mut self, path: &str, value: Value) {
        self.send_update(vec![(path.to_owned(), value)], Vec::new()).await;
    }

    /// The current state.
    pub fn get_state(&self) -> &Value {
        &self.state
    }

    /// The last rendered HTML, without the `rw:snapshot` attributes.
    pub fn get_html(&self) -> &str {
        &self.html
    }

    /// The validation errors.
    pub fn get_errors(&self) -> &Errors {
        &self.memo.errors
    }

    /// Where the last request redirects to.
    pub fn get_redirect(&self) -> Option<&str> {
        self.redirect.as_deref()
    }

    /// Events dispatched by the last request.
    // ponytail: events from `mount` are not delivered anywhere, here or in a page
    pub fn get_dispatched_events(&self) -> &[DispatchedEvent] {
        &self.dispatched_events
    }

    async fn send_update(&mut self, updates: Vec<(String, Value)>, calls: Vec<ActionCall>) {
        let state = self.state.as_object().cloned().unwrap_or_default();
        let request = Self::build_request(true);
        let update = ComponentUpdate { request, state, memo: self.memo.clone(), updates, calls };
        let updated = UpdateProcessor::run_boxed_update::<ComponentType>(update)
            .await
            .unwrap_or_else(|error| Self::fail_test(&error));
        self.keep_snapshot(&updated.snapshot);
        if let Some(html) = updated.html {
            self.html = Self::remove_snapshots(&html);
        }
        self.redirect = updated.redirect;
        self.dispatched_events = updated.dispatched_events;
    }

    fn keep_snapshot(&mut self, signed: &str) {
        let Snapshot { state, memo } = Snapshot::decode_signed(&KEY, signed).expect("the engine signed it");
        self.state = Value::Object(state);
        self.memo = memo;
    }

    fn build_request(has_wire_header: bool) -> Arc<WireRequest> {
        Arc::new(WireRequest {
            host: "localhost".to_owned(),
            path: "/".to_owned(),
            query: String::new(),
            origin: None,
            fetch_site: None,
            has_wire_header,
            csrf_token: String::new(),
            assets_url: String::new(),
            signing_key: KEY.to_vec(),
            host_request: Arc::new(()),
        })
    }

    fn fail_test(error: &WireError) -> ! {
        panic!("the request failed with status {}: {}", error.get_status(), error.get_message())
    }

    /// Drops the state attributes, so assertions only see what the user sees.
    fn remove_snapshots(html: &str) -> String {
        let mut html = html.to_owned();
        while let Some(from) = html.find(" rw:snapshot=\"") {
            let value = from + " rw:snapshot=\"".len();
            let Some(length) = html[value..].find('"') else { break };
            html.replace_range(from..=value + length, "");
        }
        html
    }
}
