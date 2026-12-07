//! The lifecycle of a page GET and of an update. Public only for generated code and `UpdateFn`.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::context::coerce;
use crate::render::Children;
use crate::{Actions, Args, BoxFuture, Component, Ctx, Dispatch, Error, Errors, Render, Reply, Req, Result};
use crate::{UpdateFn, escape, snapshot};

/// Acima disso `update` responde 413; os adaptadores também limitam a leitura.
pub const MAX_BODY: usize = 256 * 1024;
pub(crate) const MAX_NESTING: u8 = 8;
// Each component, update and call costs a pass over a state.
const MAX_COMPONENTS: usize = 50;
const MAX_UPDATES: usize = 200;
const MAX_CALLS: usize = 50;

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

#[derive(Deserialize)]
struct Body {
    v: u8,
    components: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    snapshot: String,
    #[serde(default)]
    updates: Vec<(String, Value)>,
    #[serde(default)]
    calls: Vec<Call>,
}

#[derive(Deserialize)]
pub(crate) struct Snapshot {
    pub state: Map<String, Value>,
    pub memo: Memo,
}

/// A child that redirects from `mount` has to get out of the parent's view: it travels as an error.
struct Redirected(String);

fn redirected(url: String) -> Error {
    Error { status: 303, message: "redirect".to_owned(), source: Some(Box::new(Redirected(url))) }
}

/// The URL behind a [`redirected`] error; any other error is returned.
pub(crate) fn redirect_of(mut error: Error) -> Result<String> {
    match error.source.take().map(|source| source.downcast::<Redirected>()) {
        Some(Ok(redirect)) => Ok(redirect.0),
        other => {
            error.source = other.and_then(std::result::Result::err);
            Err(error)
        }
    }
}

/// O GET da página: monta `C` e devolve o documento.
pub async fn page<C: Component>(req: Req, params: Map<String, Value>) -> Result<Reply> {
    let req = Arc::new(req);
    let mounted = match mount::<C>(&req, params, 0).await {
        Ok((mounted, _)) => mounted,
        Err(error) => return redirect_of(error).map(Reply::Redirect),
    };
    Ok(match mounted.redirect {
        Some(url) => Reply::Redirect(url),
        None => Reply::Html(with_assets(C::layout(C::TITLE, &mounted.html), &req)),
    })
}

/// O POST de atualização dos componentes da página de `C`.
pub async fn update<C: Component>(req: Req, body: &[u8]) -> Result<Reply> {
    if body.len() > MAX_BODY {
        return Err(Error::http(413, "The request is too large."));
    }
    same_origin(&req)?;

    let malformed = || Error::http(400, "Malformed update request.");
    let body: Body = serde_json::from_slice(body).map_err(|_| malformed())?;
    if body.v != 1 || body.components.is_empty() {
        return Err(malformed());
    }
    let too_many = |entry: &Entry| entry.updates.len() > MAX_UPDATES || entry.calls.len() > MAX_CALLS;
    if body.components.len() > MAX_COMPONENTS || body.components.iter().any(too_many) {
        return Err(Error::http(413, "Too many updates in one request."));
    }
    if body.components.iter().flat_map(|entry| &entry.calls).any(|call| call.m.is_some() == call.e.is_some()) {
        return Err(malformed());
    }

    // Everything is checked before any component runs.
    let req = Arc::new(req);
    let components = body
        .components
        .into_iter()
        .map(|entry| verified::<C>(&req, entry))
        .collect::<Result<Vec<(UpdateFn, UpdateRequest)>>>()?;

    let mut responses = Vec::with_capacity(components.len());
    for (run, request) in components {
        responses.push(run(request).await?);
    }
    Ok(Reply::Json(json!({ "components": responses }).to_string()))
}

/// A cross-site page can neither send `X-RW` without a preflight nor forge the other two.
fn same_origin(req: &Req) -> Result {
    // ponytail: a proxy must preserve Host, as for any Origin check
    let origin =
        |origin: &String| origin.split_once("://").is_some_and(|(_, host)| host.eq_ignore_ascii_case(&req.host));
    let allowed = req.marked
        && req.fetch_site.as_deref().is_none_or(|site| site == "same-origin")
        && req.origin.as_ref().is_none_or(origin);
    if allowed { Ok(()) } else { Err(Error::http(403, "Cross-site request refused.")) }
}

fn verified<C: Component>(req: &Arc<Req>, entry: Entry) -> Result<(UpdateFn, UpdateRequest)> {
    let Snapshot { state, memo } = decode(&req.key, &entry.snapshot)
        .ok_or_else(|| Error::http(419, "The component's snapshot was tampered with."))?;
    // Only the route that rendered a component may update it, or a looser route's middleware would apply.
    if memo.host != req.host || memo.path != page_of(req) {
        return Err(Error::http(419, "The component's snapshot belongs to another page."));
    }
    let run = C::find(&memo.name, MAX_NESTING).ok_or_else(|| Error::http(404, "Unknown component."))?;
    Ok((run, UpdateRequest { req: req.clone(), state, memo, updates: entry.updates, calls: entry.calls }))
}

pub(crate) fn decode(key: &[u8], signed: &str) -> Option<Snapshot> {
    serde_json::from_str(snapshot::verify(key, signed)?).ok()
}

/// `UpdateFn` of `C`.
pub fn update_boxed<C: Component>(request: UpdateRequest) -> BoxFuture<'static, Result<Updated>> {
    Box::pin(run::<C>(request))
}

async fn run<C: Component>(request: UpdateRequest) -> Result<Updated> {
    let UpdateRequest { req, state, mut memo, updates, calls } = request;
    let mut state = Value::Object(state);
    // ponytail: the whole state is deserialized once per update; patch in place if states get big
    let mut component =
        C::deserialize(&state).map_err(|_| Error::http(419, "The snapshot no longer fits the component."))?;

    let mut paths = Vec::with_capacity(updates.len());
    for (path, value) in updates {
        let field = path.split('.').next().unwrap_or(&path);
        if C::LOCKED.contains(&field) {
            return Err(Error::http(403, format!("The property `{field}` is locked.")));
        }
        if state.get(field).is_none() {
            return Err(Error::http(404, format!("No property `{field}`.")));
        }
        component = assign(&mut state, &path, value)?;
        paths.push(path);
    }

    let mut cx = Ctx::new(memo.id.clone(), req.host_request.clone(), std::mem::take(&mut memo.errors));
    for path in &paths {
        let outcome = Actions::updated(&mut component, &mut cx, path).await;
        swallow_invalid(&mut cx, outcome)?;
    }

    for call in calls {
        let methods: Vec<&str> = match (&call.m, &call.e) {
            (Some(method), _) => vec![method.as_str()],
            (None, event) => C::LISTENERS
                .iter()
                .filter(|(name, _)| event.as_deref() == Some(*name))
                .map(|(_, method)| *method)
                .collect(),
        };
        if methods.is_empty() {
            return Err(Error::http(404, "No listener for this event."));
        }
        for method in methods {
            match Actions::call(&mut component, &mut cx, method, Args::new(call.a.clone())).await {
                Ok(true) => {}
                Ok(false) => return Err(Error::http(404, format!("No action `{method}`."))),
                Err(error) => swallow_invalid(&mut cx, Err(error))?,
            }
        }
    }

    let mut html = None;
    if !cx.skip_render && cx.redirect.is_none() {
        let previous = std::mem::take(&mut memo.children);
        // ponytail: the nesting depth restarts at 0 for an updated child; snapshots could carry it
        match view(&component, &req, cx.errors.clone(), previous, 0).await {
            Ok((rendered, children)) => {
                memo.children = children;
                html = Some(with_attributes::<C>(&rendered, &root_attributes::<C>(&cx.id))?.0);
            }
            Err(error) => cx.redirect = Some(redirect_of(error)?),
        }
    }

    let query = query_of(&component)?;
    memo.errors = cx.errors;
    Ok(Updated {
        snapshot: take_snapshot(&req.key, &component, &memo)?,
        html,
        dispatch: cx.dispatches,
        query,
        redirect: cx.redirect,
    })
}

/// Mounts `C`. Returns it with its signed snapshot.
pub(crate) async fn mount<C: Component>(
    req: &Arc<Req>,
    params: Map<String, Value>,
    depth: u8,
) -> Result<(Mounted, String)> {
    let id = format!("{:016x}", RandomState::new().hash_one(0u8));
    let mut component = C::default();
    let mut state = Value::Object(state_of(&component)?);
    for (name, value) in &params {
        if state.get(name).is_some() {
            component = assign(&mut state, name, value.clone())?;
        }
    }

    let mut cx = Ctx::new(id.clone(), req.host_request.clone(), Errors::new());
    let outcome = Actions::mount(&mut component, &mut cx, Args::new(Value::Object(params))).await;
    swallow_invalid(&mut cx, outcome)?;

    // Only an update is marked, and only the page GET has a query string meant for the components.
    if !req.marked && !C::URL.is_empty() {
        let mut state = Value::Object(state_of(&component)?);
        for (field, key) in C::URL {
            let found = form_urlencoded::parse(req.query.as_bytes()).find(|(name, _)| name == key);
            let Some((_, value)) = found else { continue };
            // A hand-edited URL is no reason to fail the page: a value that does not fit is ignored.
            let mut next = state.clone();
            if let Ok(filled) = assign(&mut next, field, Value::String(value.into_owned())) {
                (component, state) = (filled, next);
            }
        }
    }

    let (rendered, children) = if cx.redirect.is_some() {
        ("<div></div>".to_owned(), Children::new())
    } else {
        view(&component, req, cx.errors.clone(), Children::new(), depth).await?
    };

    let memo = Memo {
        id: id.clone(),
        name: C::NAME.to_owned(),
        host: req.host.clone(),
        path: page_of(req),
        children,
        errors: cx.errors,
    };
    let signed = take_snapshot(&req.key, &component, &memo)?;
    let attributes = format!("{} rw:snapshot=\"{}\"", root_attributes::<C>(&id), escape(&signed));
    let (html, tag) = with_attributes::<C>(&rendered, &attributes)?;

    Ok((Mounted { html, id, tag, redirect: cx.redirect }, signed))
}

/// `Render::child`: a known key becomes a stub, a new one mounts in place.
pub(crate) fn child<'a, C: Component>(
    cx: &'a mut Render,
    out: &'a mut String,
    key: String,
    params: Value,
) -> BoxFuture<'a, Result> {
    Box::pin(async move {
        if cx.children.contains_key(&key) {
            return Err(Error::http(500, format!("Two nested components have the key `{key}`.")));
        }
        // The previous children come from the signed snapshot, so they are safe to emit.
        // ponytail: a key reused for another component type keeps the old one; keys should name the type
        if let Some((tag, id)) = cx.previous.get(&key) {
            out.push_str(&format!("<{tag} rw:id=\"{id}\" rw:stub></{tag}>"));
            let entry = (tag.clone(), id.clone());
            cx.children.insert(key, entry);
            return Ok(());
        }

        let depth = cx.depth + 1;
        if depth >= MAX_NESTING {
            return Err(Error::http(500, "Components are nested too deeply."));
        }
        let params = match params {
            Value::Object(params) => params,
            Value::Null => Map::new(),
            _ => return Err(Error::http(500, "The parameters of a nested component must be named.")),
        };
        let (mounted, _) = mount::<C>(&cx.req, params, depth).await?;
        if let Some(url) = mounted.redirect {
            return Err(redirected(url));
        }
        out.push_str(&mounted.html);
        cx.children.insert(key, (mounted.tag, mounted.id));
        Ok(())
    })
}

async fn view<C: Component>(
    component: &C,
    req: &Arc<Req>,
    errors: Errors,
    previous: Children,
    depth: u8,
) -> Result<(String, Children)> {
    let mut render = Render::new(req.clone(), errors, previous, depth);
    let mut html = String::new();
    component.render(&mut render, &mut html).await?;
    Ok((html, render.children))
}

/// Validation failures fill the error bag; every other error stops the request.
fn swallow_invalid(cx: &mut Ctx, outcome: Result) -> Result {
    let Err(error) = outcome else { return Ok(()) };
    match error.source.as_ref().and_then(|source| source.downcast_ref::<Errors>()) {
        Some(invalid) => {
            cx.errors.extend(invalid.clone());
            Ok(())
        }
        None => Err(error),
    }
}

fn state_of<C: Component>(component: &C) -> Result<Map<String, Value>> {
    match serde_json::to_value(component) {
        Ok(Value::Object(state)) => Ok(state),
        _ => Err(Error::http(500, format!("The component `{}` must serialize to a JSON object.", C::NAME))),
    }
}

/// Sets one property path, coercing a string from the browser when the typed field needs it.
fn assign<C: Component>(state: &mut Value, path: &str, value: Value) -> Result<C> {
    let coerced = coerce(&value);
    for value in std::iter::once(value).chain(coerced) {
        if !snapshot::data_set(state, path, value) {
            break;
        }
        if let Ok(component) = C::deserialize(&*state) {
            return Ok(component);
        }
    }
    Err(Error::http(422, format!("Invalid value for the property `{path}`.")))
}

/// `#[url]` fields as query values; `null` removes the key because the field is at its default.
fn query_of<C: Component>(component: &C) -> Result<Option<Map<String, Value>>> {
    if C::URL.is_empty() {
        return Ok(None);
    }
    let (state, default) = (state_of(component)?, state_of(&C::default())?);
    let query = C::URL
        .iter()
        .map(|(field, key)| {
            let value = match state.get(*field) {
                value if value == default.get(*field) => Value::Null,
                Some(Value::String(text)) => Value::String(text.clone()),
                Some(Value::Null) | None => Value::Null,
                // ponytail: lists and structs go out as JSON text and are not read back
                Some(value) => Value::String(value.to_string()),
            };
            ((*key).to_owned(), value)
        })
        .collect();
    Ok(Some(query))
}

fn take_snapshot<C: Component>(key: &[u8], component: &C, memo: &Memo) -> Result<String> {
    let json = json!({ "state": state_of(component)?, "memo": memo }).to_string();
    Ok(snapshot::sign(key, &json))
}

fn root_attributes<C: Component>(id: &str) -> String {
    let mut attributes = format!("rw:id=\"{}\" rw:name=\"{}\"", escape(id), escape(C::NAME));
    if !C::LISTENERS.is_empty() {
        let events: Vec<_> = C::LISTENERS.iter().map(|(event, _)| *event).collect();
        attributes.push_str(&format!(" rw:on=\"{}\"", escape(&events.join(","))));
    }
    attributes
}

fn with_attributes<C: Component>(html: &str, attributes: &str) -> Result<(String, String)> {
    snapshot::insert_attributes(html, attributes)
        .ok_or_else(|| Error::http(500, format!("The view of `{}` has no root element.", C::NAME)))
}

/// The page's path and query, which its snapshots are bound to and its updates are posted to.
/// Exactly one leading `/`: `//host` or `/\host` would send updates, and the token, elsewhere.
fn page_of(req: &Req) -> String {
    let path = format!("/{}", req.path.trim_start_matches(['/', '\\']));
    if req.query.is_empty() { path } else { format!("{path}?{}", req.query) }
}

fn with_assets(mut html: String, req: &Req) -> String {
    let assets = escape(&req.assets);
    let style = format!("<link rel=\"stylesheet\" href=\"{assets}/rw.css\">");
    let script = format!(
        "<script type=\"module\" src=\"{assets}/rw.js\" data-rw-url=\"{}\" data-rw-csrf=\"{}\"></script>",
        escape(&page_of(req)),
        escape(&req.csrf),
    );
    let head = html.find("</head>").unwrap_or(0);
    html.insert_str(head, &style);
    let body = html.rfind("</body>").unwrap_or(html.len());
    html.insert_str(body, &script);
    html
}
