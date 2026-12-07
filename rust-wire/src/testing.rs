//! Drive a component without HTTP.

use std::marker::PhantomData;
use std::sync::Arc;

use serde_json::{Map, Value};

use crate::engine::{self, Call, Memo, Snapshot, UpdateRequest};
use crate::{Component, Dispatch, Error, Errors, Req};

const KEY: [u8; 32] = [7; 32];

/// A mounted component under test. Every method that runs a request panics when the request fails.
///
/// There is no HTTP request, so `cx.host::<T>()` panics for any `T` but `()`.
pub struct Tester<C: Component> {
    component: PhantomData<C>,
    state: Value,
    memo: Memo,
    html: String,
    redirect: Option<String>,
    dispatched: Vec<Dispatch>,
}

fn request(marked: bool) -> Arc<Req> {
    Arc::new(Req {
        host: "localhost".to_owned(),
        path: "/".to_owned(),
        query: String::new(),
        origin: None,
        fetch_site: None,
        marked,
        csrf: String::new(),
        assets: String::new(),
        key: KEY.to_vec(),
        host_request: Arc::new(()),
    })
}

fn fail(error: &Error) -> ! {
    panic!("the request failed with status {}: {}", error.status, error.message)
}

impl<C: Component> Tester<C> {
    /// Mounts `C` with `params` (a JSON object or `null`).
    pub async fn mount(params: Value) -> Self {
        let params = match params {
            Value::Object(params) => params,
            Value::Null => Map::new(),
            other => panic!("mount params must be a JSON object, not {other}"),
        };
        let mut tester = Self {
            component: PhantomData,
            state: Value::Null,
            memo: Memo::default(),
            html: String::new(),
            redirect: None,
            dispatched: Vec::new(),
        };
        match engine::mount::<C>(&request(false), params, 0).await {
            Ok((mounted, signed)) => {
                tester.keep(&signed);
                tester.html = without_snapshots(&mounted.html);
                tester.redirect = mounted.redirect;
            }
            Err(error) => tester.redirect = Some(engine::redirect_of(error).unwrap_or_else(|error| fail(&error))),
        }
        tester
    }

    /// Calls an action with a JSON array of arguments.
    pub async fn call(&mut self, method: &str, args: Value) {
        let call = Call { m: Some(method.to_owned()), e: None, a: args };
        self.send(Vec::new(), vec![call]).await;
    }

    /// Updates a property, as `rw:model` does.
    pub async fn set(&mut self, path: &str, value: Value) {
        self.send(vec![(path.to_owned(), value)], Vec::new()).await;
    }

    /// The current state.
    pub fn state(&self) -> &Value {
        &self.state
    }

    /// The last rendered HTML, without the `rw:snapshot` attributes.
    pub fn html(&self) -> &str {
        &self.html
    }

    /// The error bag.
    pub fn errors(&self) -> &Errors {
        &self.memo.errors
    }

    /// Where the last request redirects to.
    pub fn redirect(&self) -> Option<&str> {
        self.redirect.as_deref()
    }

    /// Events dispatched by the last request.
    // ponytail: events from `mount` are not delivered anywhere, here or in a page
    pub fn dispatched(&self) -> &[Dispatch] {
        &self.dispatched
    }

    async fn send(&mut self, updates: Vec<(String, Value)>, calls: Vec<Call>) {
        let state = self.state.as_object().cloned().unwrap_or_default();
        let request = UpdateRequest { req: request(true), state, memo: self.memo.clone(), updates, calls };
        let updated = engine::update_boxed::<C>(request).await.unwrap_or_else(|error| fail(&error));
        self.keep(&updated.snapshot);
        if let Some(html) = updated.html {
            self.html = without_snapshots(&html);
        }
        self.redirect = updated.redirect;
        self.dispatched = updated.dispatch;
    }

    fn keep(&mut self, signed: &str) {
        let Snapshot { state, memo } = engine::decode(&KEY, signed).expect("the engine signed it");
        self.state = Value::Object(state);
        self.memo = memo;
    }
}

/// Drops the state attributes, so assertions only see what the user sees.
fn without_snapshots(html: &str) -> String {
    let mut html = html.to_owned();
    while let Some(from) = html.find(" rw:snapshot=\"") {
        let value = from + " rw:snapshot=\"".len();
        let Some(length) = html[value..].find('"') else { break };
        html.replace_range(from..=value + length, "");
    }
    html
}
