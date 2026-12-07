//! The browser side of rust-wire.

mod logic;
mod morph;

use js_sys::{Array, JSON, Object, Reflect};
use logic::Value;
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{Document, Element, Event, Window};

const ROOT: &str = "[rw\\:id]";
const MODELS: &str = "[rw\\:model],[rw\\:model\\.live],[rw\\:model\\.blur]";

#[derive(Default)]
struct App {
    url: String,
    csrf: String,
    in_flight: bool,
    /// Calls waiting per component root.
    queue: Vec<(Element, Vec<JsValue>)>,
}

thread_local!(static APP: RefCell<App> = RefCell::default());

// Never hold this borrow across a DOM call: removing a focused node fires events synchronously.
fn app<T>(f: impl FnOnce(&mut App) -> T) -> T {
    APP.with_borrow_mut(f)
}

/// One component of the request in flight.
struct Flight {
    root: Element,
    /// Model values as they were when the request was built.
    sent: Vec<(Element, Option<Value>)>,
    /// Loading state to take back: (element, is a class, name).
    added: Vec<(Element, bool, String)>,
}

#[wasm_bindgen(start)]
pub fn start() {
    let Ok(Some(script)) = document().query_selector("script[data-rw-url]") else { return };
    app(|a| {
        a.url = script.get_attribute("data-rw-url").unwrap_or_default();
        a.csrf = script.get_attribute("data-rw-csrf").unwrap_or_default();
    });
    adopt();
    for (dom, name) in [
        ("click", "click"),
        ("submit", "submit"),
        ("input", "input"),
        ("change", "change"),
        ("keydown", "keydown"),
        ("keyup", "keyup"),
        ("focusin", "focus"),
        ("focusout", "blur"),
    ] {
        let listener = Closure::<dyn FnMut(Event)>::new(move |event| handle(name, &event));
        let _ = document().add_event_listener_with_callback(dom, listener.as_ref().unchecked_ref());
        listener.forget();
    }
}

fn window() -> Window {
    web_sys::window().expect("window")
}

fn document() -> Document {
    window().document().expect("document")
}

fn get(object: &JsValue, key: &str) -> JsValue {
    Reflect::get(object, &key.into()).unwrap_or(JsValue::UNDEFINED)
}

fn set(object: &JsValue, key: &str, value: impl Into<JsValue>) {
    let _ = Reflect::set(object, &key.into(), &value.into());
}

fn object(entries: &[(&str, JsValue)]) -> JsValue {
    let object = Object::new();
    for (key, value) in entries {
        set(&object, key, value.clone());
    }
    object.into()
}

/// `element` itself and its descendants matching `selector`.
fn query(element: &Element, selector: &str) -> Vec<Element> {
    let mut found = Vec::new();
    if element.matches(selector).unwrap_or(false) {
        found.push(element.clone());
    }
    if let Ok(list) = element.query_selector_all(selector) {
        found.extend((0..list.length()).filter_map(|i| list.get(i)?.dyn_into().ok()));
    }
    found
}

fn all(selector: &str) -> Vec<Element> {
    document().document_element().map(|e| query(&e, selector)).unwrap_or_default()
}

/// Like `query`, without what belongs to nested components.
fn owned(root: &Element, selector: &str) -> Vec<Element> {
    let mine = |e: &Element| e.closest(ROOT).ok().flatten().as_ref() == Some(root);
    query(root, selector).into_iter().filter(mine).collect()
}

/// Moves new snapshots from the attribute to the `__rw` property and fills their models.
fn adopt() {
    for root in all("[rw\\:snapshot]") {
        set(&root, "__rw", root.get_attribute("rw:snapshot").unwrap_or_default());
        let _ = root.remove_attribute("rw:snapshot");
        set_models(&root, &[]);
    }
}

fn state(root: &Element) -> JsValue {
    let snapshot = get(root, "__rw").as_string().unwrap_or_default();
    let json = snapshot.split_once('.').and_then(|(_, json)| JSON::parse(json).ok());
    json.map_or(JsValue::UNDEFINED, |json| get(&json, "state"))
}

fn model_path(element: &Element) -> Option<String> {
    ["rw:model", "rw:model.live", "rw:model.blur"].iter().find_map(|name| element.get_attribute(name))
}

// ponytail: integers beyond 2^53 are rounded by JSON.parse, send them as strings if that matters
fn scalar(value: &JsValue) -> String {
    value.as_string().unwrap_or_else(|| JSON::stringify(value).map(String::from).unwrap_or_default())
}

fn state_at(state: &JsValue, path: &str) -> Value {
    let value = path.split('.').fold(state.clone(), |value, key| get(&value, key));
    if let Some(b) = value.as_bool() {
        Value::Bool(b)
    } else if Array::is_array(&value) {
        Value::List(Array::from(&value).iter().map(|v| scalar(&v)).collect())
    } else if value.is_string() || value.as_f64().is_some() {
        Value::Text(scalar(&value))
    } else {
        Value::Null
    }
}

fn options(select: &Element) -> Vec<JsValue> {
    Array::from(&get(select, "options")).iter().collect()
}

/// `None` for a radio button that is not checked.
fn read(element: &Element) -> Option<Value> {
    let text = || Value::Text(get(element, "value").as_string().unwrap_or_default());
    let checked = || get(element, "checked").is_truthy();
    match get(element, "type").as_string().as_deref() {
        Some("checkbox") => Some(Value::Bool(checked())),
        Some("radio") => checked().then(text),
        Some("select-multiple") => {
            let selected = options(element).into_iter().filter(|o| get(o, "selected").is_truthy());
            Some(Value::List(selected.map(|o| scalar(&get(&o, "value"))).collect()))
        }
        _ => Some(text()),
    }
}

fn write(element: &Element, value: &Value) {
    let text = match value {
        Value::Text(t) => t.clone(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    };
    match get(element, "type").as_string().as_deref() {
        Some("checkbox") => set(element, "checked", *value == Value::Bool(true)),
        Some("radio") => set(element, "checked", get(element, "value").as_string() == Some(text)),
        Some("select-multiple") => {
            for option in options(element) {
                let v = scalar(&get(&option, "value"));
                set(&option, "selected", matches!(value, Value::List(l) if l.contains(&v)));
            }
        }
        // Rewriting an equal value would move the caret.
        _ if get(element, "value").as_string().as_ref() != Some(&text) => set(element, "value", text),
        _ => {}
    }
}

/// Fills the models from the state, except the `edited` ones.
fn set_models(root: &Element, edited: &[Element]) {
    let state = state(root);
    for element in owned(root, MODELS) {
        if let Some(path) = model_path(&element).filter(|_| !edited.contains(&element)) {
            write(&element, &state_at(&state, &path));
        }
    }
}

fn handle(name: &str, event: &Event) {
    let Some(target) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else { return };
    let Ok(Some(root)) = target.closest(ROOT) else { return };
    if name == "input" && target.has_attribute("rw:model.live") {
        debounce(root.clone());
    }
    if name == "change" && target.has_attribute("rw:model.blur") {
        enqueue(&root, None);
    }
    let mut next = Some(target.clone());
    while let Some(element) = next {
        let mut stop = false;
        for attribute in element.get_attribute_names().iter().filter_map(|n| n.as_string()) {
            let Some((kind, modifiers)) = logic::split_attribute(&attribute) else { continue };
            if kind != name {
                continue;
            }
            if name == "submit" {
                event.prevent_default();
            }
            if modifiers.contains(&"self") && element != target {
                continue;
            }
            if name.starts_with("key") && !logic::key_matches(&modifiers, &scalar(&get(event, "key"))) {
                continue;
            }
            if modifiers.contains(&"prevent") {
                event.prevent_default();
            }
            if modifiers.contains(&"stop") {
                event.stop_propagation();
                stop = true;
            }
            let value = element.get_attribute(&attribute).unwrap_or_default();
            match logic::parse_call(&value).and_then(|(m, args)| Some((m, JSON::parse(&args).ok()?))) {
                Some((method, args)) => enqueue(&root, Some(object(&[("m", method.into()), ("a", args)]))),
                None => web_sys::console::error_2(&"rust-wire: bad action".into(), &value.into()),
            }
        }
        next = if stop || element == root { None } else { element.parent_element() };
    }
    flush();
}

/// 150 ms after the last keystroke. Superseded timers fire and find a newer generation.
fn debounce(root: Element) {
    let generation = get(&root, "__rwTimer").as_f64().unwrap_or(0.0) + 1.0;
    set(&root, "__rwTimer", generation);
    let later = Closure::once_into_js(move || {
        if get(&root, "__rwTimer").as_f64() == Some(generation) {
            enqueue(&root, None);
            flush();
        }
    });
    let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(later.unchecked_ref(), 150);
}

/// Without a call it only asks for the models to be synced.
fn enqueue(root: &Element, call: Option<JsValue>) {
    app(|a| {
        let at = a.queue.iter().position(|(r, _)| r == root).unwrap_or_else(|| {
            a.queue.push((root.clone(), Vec::new()));
            a.queue.len() - 1
        });
        a.queue[at].1.extend(call);
    });
}

/// Sends everything queued, unless a request is already in flight.
fn flush() {
    // The server takes at most 50 components per request.
    let batch: Vec<_> = app(|a| {
        let n = if a.in_flight { 0 } else { a.queue.len().min(50) };
        a.queue.drain(..n).collect()
    });
    if batch.is_empty() {
        return;
    }
    let components = Array::new();
    let mut flights = Vec::new();
    for (root, calls) in batch {
        let Some(snapshot) = get(&root, "__rw").as_string().filter(|_| root.is_connected()) else { continue };
        let state = state(&root);
        let updates = Array::new();
        let mut sent = Vec::new();
        for element in owned(&root, MODELS) {
            let value = read(&element);
            if let (Some(path), Some(value)) = (model_path(&element), &value)
                && logic::differs(value, &state_at(&state, &path))
            {
                let json = match value {
                    Value::Null => JsValue::NULL,
                    Value::Bool(b) => (*b).into(),
                    Value::Text(t) => t.into(),
                    Value::List(l) => l.iter().map(JsValue::from).collect::<Array>().into(),
                };
                updates.push(&Array::of2(&path.into(), &json));
            }
            sent.push((element, value));
        }
        if calls.is_empty() && updates.length() == 0 {
            continue;
        }
        let added = loading(&root, !calls.is_empty());
        components.push(&object(&[
            ("snapshot", snapshot.into()),
            ("updates", updates.into()),
            ("calls", calls.into_iter().collect::<Array>().into()),
        ]));
        flights.push(Flight { root, sent, added });
    }
    if flights.is_empty() {
        return flush();
    }
    app(|a| a.in_flight = true);
    let body = object(&[("v", 1.into()), ("components", components.into())]);
    spawn_local(async move {
        match post(&body).await {
            Ok((200, text)) => match JSON::parse(&text).map(|json| get(&json, "components")) {
                Ok(components) if Array::is_array(&components) => apply(flights, &Array::from(&components)),
                _ => fail(flights, 200, &text),
            },
            Ok((419, _)) => drop(window().location().reload()),
            Ok((status, text)) => fail(flights, status, &text),
            Err(error) => fail(flights, 0, &format!("{error:?}")),
        }
    });
}

/// `rw:loading.attr` waits for an action: disabling a button because a `.blur` sync started on its
/// mousedown would swallow the click.
fn loading(root: &Element, action: bool) -> Vec<(Element, bool, String)> {
    let mut added = Vec::new();
    let mut attribute = |element: &Element, name: &str, value: &str| {
        if !element.has_attribute(name) && element.set_attribute(name, value).is_ok() {
            added.push((element.clone(), false, name.to_string()));
        }
    };
    attribute(root, "rw:busy", "");
    attribute(root, "aria-busy", "true");
    if action {
        for element in owned(root, "[rw\\:loading\\.attr]") {
            let name = element.get_attribute("rw:loading.attr").unwrap_or_default();
            attribute(&element, &name, &name);
        }
    }
    for element in owned(root, "[rw\\:loading\\.class]") {
        for class in element.get_attribute("rw:loading.class").unwrap_or_default().split_whitespace() {
            if !element.class_list().contains(class) && element.class_list().add_1(class).is_ok() {
                added.push((element.clone(), true, class.to_string()));
            }
        }
    }
    added
}

// Done before the morph, so that whatever the server renders wins.
fn unload(flights: &[Flight]) {
    for (element, class, name) in flights.iter().flat_map(|f| &f.added) {
        let _ = if *class { element.class_list().remove_1(name) } else { element.remove_attribute(name) };
    }
}

async fn post(body: &JsValue) -> Result<(u16, String), JsValue> {
    let (url, csrf) = app(|a| (a.url.clone(), a.csrf.clone()));
    let headers = object(&[("Content-Type", "application/json".into()), ("X-RW", "1".into())]);
    if !csrf.is_empty() {
        set(&headers, "X-CSRF-TOKEN", csrf);
    }
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    init.set_headers(&headers);
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    init.set_body(&JSON::stringify(body)?.into());
    let response: web_sys::Response =
        JsFuture::from(window().fetch_with_str_and_init(&url, &init)).await?.dyn_into()?;
    let text = JsFuture::from(response.text()?).await?;
    Ok((response.status(), text.as_string().unwrap_or_default()))
}

fn fail(flights: Vec<Flight>, status: u16, body: &str) {
    unload(&flights);
    web_sys::console::error_3(&"rust-wire: update failed".into(), &status.into(), &body.into());
    emit("rw:error", &object(&[("status", status.into()), ("body", body.into())]));
    app(|a| {
        a.queue.clear();
        a.in_flight = false;
    });
}

fn emit(name: &str, detail: &JsValue) {
    let init = web_sys::CustomEventInit::new();
    init.set_detail(detail);
    if let Ok(event) = web_sys::CustomEvent::new_with_event_init_dict(name, &init) {
        let _ = window().dispatch_event(&event);
    }
}

fn apply(mut flights: Vec<Flight>, components: &Array) {
    unload(&flights);
    if let Some(url) = components.iter().find_map(|c| get(&c, "redirect").as_string()) {
        let _ = window().location().assign(&url);
        return app(|a| {
            a.queue.clear();
            a.in_flight = false;
        });
    }
    // What the user changed while the request was out is theirs. Read before the morph, which may
    // itself change a value.
    let edited: Vec<Element> =
        flights.iter().flat_map(|f| &f.sent).filter(|(e, sent)| read(e) != *sent).map(|(e, _)| e.clone()).collect();
    // `in_flight` stays set while the DOM changes, so events fired by it only queue.
    for (flight, component) in flights.iter_mut().zip(components.iter()) {
        if let Some(root) = get(&component, "html").as_string().and_then(|h| morph::morph_root(&flight.root, &h)) {
            // Calls queued for a replaced root follow it.
            app(|a| a.queue.iter_mut().filter(|(r, _)| *r == flight.root).for_each(|(r, _)| *r = root.clone()));
            flight.root = root;
        }
        set(&flight.root, "__rw", get(&component, "snapshot"));
    }
    adopt();
    for (flight, component) in flights.iter().zip(components.iter()) {
        set_models(&flight.root, &edited);
        update_query(&get(&component, "query"));
        let dispatch = get(&component, "dispatch");
        if Array::is_array(&dispatch) {
            Array::from(&dispatch).iter().for_each(|d| deliver(&flight.root, &d));
        }
    }
    app(|a| a.in_flight = false);
    flush();
}

fn deliver(origin: &Element, dispatch: &JsValue) {
    let (event, args) = (scalar(&get(dispatch, "event")), get(dispatch, "args"));
    let to = get(dispatch, "to").as_string();
    // ponytail: no loop guard for listeners that re-dispatch
    for target in all("[rw\\:on]") {
        let listens = target.get_attribute("rw:on").unwrap_or_default().split(',').any(|e| e == event);
        let addressed = match to.as_deref() {
            None => true,
            Some("self") => target == *origin,
            name => target.get_attribute("rw:name").as_deref() == name,
        };
        if listens && addressed {
            enqueue(&target, Some(object(&[("e", event.as_str().into()), ("a", args.clone())])));
        }
    }
    emit(&event, &args);
}

fn update_query(changes: &JsValue) {
    if !changes.is_object() {
        return;
    }
    let encode = |text: &str| String::from(js_sys::encode_uri_component(text));
    let changes: Vec<_> = Object::keys(changes.unchecked_ref::<Object>())
        .iter()
        .filter_map(|k| k.as_string())
        .map(|k| (encode(&k), get(changes, &k).as_string().map(|v| encode(&v))))
        .collect();
    let location = window().location();
    let query = logic::merge_query(&location.search().unwrap_or_default(), &changes);
    let url = location.pathname().unwrap_or_default() + &query + &location.hash().unwrap_or_default();
    if let Ok(history) = window().history() {
        let state = history.state().unwrap_or(JsValue::NULL);
        let _ = history.replace_state_with_url(&state, "", Some(&url));
    }
}
