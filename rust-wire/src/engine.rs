//! The lifecycle of a page GET and of an update. Public only for generated code and `UpdateFn`.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::render::Children;
use crate::{BoxFuture, Component, Dispatch, Errors, Render, Reply, Req, Result};

/// `update` answers 413 above it; adapters also cap the read.
pub const MAX_BODY: usize = 256 * 1024;
pub(crate) const MAX_NESTING: u8 = 8;

/// The signed part of a snapshot besides the state.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Memo {
    pub id: String,
    pub name: String,
    pub host: String,
    /// Path plus `?query`, as requested on the GET.
    pub path: String,
    pub children: Children,
    pub errors: Errors,
}

/// `{"m": method, "a": args}` or `{"e": event, "a": args}`.
#[derive(Debug, Clone, Deserialize)]
pub struct Call {
    pub m: Option<String>,
    pub e: Option<String>,
    #[serde(default)]
    pub a: Value,
}

/// One verified component of an update request.
pub struct UpdateRequest {
    pub req: Arc<Req>,
    pub state: Map<String, Value>,
    pub memo: Memo,
    pub updates: Vec<(String, Value)>,
    pub calls: Vec<Call>,
}

/// One component object of the update response.
#[derive(Debug, Serialize)]
pub struct Updated {
    pub snapshot: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dispatch: Vec<Dispatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<Map<String, Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub redirect: Option<String>,
}

/// A freshly mounted component.
pub(crate) struct Mounted {
    pub html: String,
    pub id: String,
    pub tag: String,
    pub redirect: Option<String>,
}

/// The page GET.
pub async fn page<C: Component>(req: Req, params: Map<String, Value>) -> Result<Reply> {
    todo!()
}

/// The update POST.
pub async fn update<C: Component>(req: Req, body: &[u8]) -> Result<Reply> {
    todo!()
}

/// `UpdateFn` of `C`.
pub fn update_boxed<C: Component>(request: UpdateRequest) -> BoxFuture<'static, Result<Updated>> {
    todo!()
}

pub(crate) fn child<'a, C: Component>(
    cx: &'a mut Render,
    out: &'a mut String,
    key: String,
    params: Value,
) -> BoxFuture<'a, Result> {
    todo!()
}
