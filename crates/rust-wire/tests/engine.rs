//! The engine through `page` and `update`, with hand-written components.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rust_wire::testing::ComponentTester;
use rust_wire::{
    ActionArguments, Actions, Component, ComponentContext, ComponentError, Errors, HtmlEscaper, PageRenderer,
};
use rust_wire::{ConfigurationError, WireError};
use rust_wire::{RequestLimits, Result, UpdateHandler, UpdateProcessor, ViewRenderer, WireRequest, WireResponse};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

static MARKS: AtomicUsize = AtomicUsize::new(0);

#[derive(Default, Serialize, Deserialize)]
struct Counter {
    count: i64,
    step: i64,
    label: String,
}

impl Actions for Counter {
    const LISTENERS: &'static [(&'static str, &'static str)] = &[("bumped", "add")];

    async fn mount_component(&mut self, context: &mut ComponentContext, mut arguments: ActionArguments) -> Result {
        self.step = arguments.take_argument::<Option<i64>>("step")?.unwrap_or(1);
        if arguments.take_argument::<Option<bool>>("away")?.unwrap_or(false) {
            context.redirect("/away");
        }
        Ok(())
    }

    async fn run_updated_hooks(&mut self, _context: &mut ComponentContext, path: &str) -> Result {
        if path == "label" {
            self.label.truncate(5);
        }
        Ok(())
    }

    async fn call_action(
        &mut self,
        context: &mut ComponentContext,
        method: &str,
        mut arguments: ActionArguments,
    ) -> Result<bool> {
        match method {
            "add" => self.count += arguments.take_argument::<i64>("by")?,
            "bump" => context.dispatch("bumped", (self.step,)),
            "mark" => drop(MARKS.fetch_add(1, Ordering::SeqCst)),
            "invalid" => {
                let errors = Errors::from([("label".to_owned(), vec!["Required <b>".to_owned()])]);
                return Err(ComponentError::ValidationFailed { errors }.into());
            }
            "fix" => context.clear_errors(),
            "leave" => context.redirect("/done"),
            "quiet" => context.skip_render(),
            "boom" => return Err("kaboom".into()),
            _ => return Ok(false),
        }
        Ok(true)
    }
}

impl Component for Counter {
    const NAME: &'static str = "counter";
    const TITLE: &'static str = "Counter";
    const LOCKED: &'static [&'static str] = &["step"];
    const URL: &'static [(&'static str, &'static str)] = &[("count", "c")];

    async fn render(&self, renderer: &mut ViewRenderer, output: &mut String) -> Result {
        let error = renderer.get_error("label").map(HtmlEscaper::escape_text).unwrap_or_default();
        output.push_str(&format!("<div><output>{}</output><em>{error}</em></div>", self.count));
        Ok(())
    }

    fn find_update_handler(name: &str, depth: u8) -> Option<UpdateHandler> {
        (depth > 0 && name == Self::NAME).then_some(UpdateProcessor::run_boxed_update::<Self> as UpdateHandler)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Parent {
    items: Vec<String>,
}

impl Actions for Parent {
    async fn call_action(
        &mut self,
        _context: &mut ComponentContext,
        method: &str,
        mut arguments: ActionArguments,
    ) -> Result<bool> {
        match method {
            "push" => self.items.push(arguments.take_argument("item")?),
            "shift" => drop(self.items.remove(0)),
            _ => return Ok(false),
        }
        Ok(true)
    }
}

impl Component for Parent {
    const NAME: &'static str = "parent";

    async fn render(&self, renderer: &mut ViewRenderer, output: &mut String) -> Result {
        output.push_str("<ul>");
        for item in &self.items {
            let parameters = if item == "away" { json!({ "away": true }) } else { json!({ "count": item }) };
            renderer.render_child::<Counter>(output, item.clone(), parameters).await?;
        }
        output.push_str("</ul>");
        Ok(())
    }

    fn find_update_handler(name: &str, depth: u8) -> Option<UpdateHandler> {
        if depth == 0 {
            None
        } else if name == Self::NAME {
            Some(UpdateProcessor::run_boxed_update::<Self>)
        } else {
            Counter::find_update_handler(name, depth - 1)
        }
    }
}

fn build_request(path: &str, query: &str) -> WireRequest {
    WireRequest {
        host: "example.com".to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        origin: None,
        fetch_site: None,
        has_wire_header: false,
        csrf_token: "tok\"en".to_owned(),
        assets_url: "/_rw/1".to_owned(),
        signing_key: vec![1; 32],
        host_request: Arc::new(()),
    }
}

fn build_post(path: &str, query: &str) -> WireRequest {
    let fetch_site = Some("same-origin".to_owned());
    WireRequest { has_wire_header: true, fetch_site, ..build_request(path, query) }
}

fn unescape_html(text: &str) -> String {
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#039;", "'").replace("&amp;", "&")
}

fn find_snapshots(html: &str) -> Vec<String> {
    html.split("rw:snapshot=\"").skip(1).map(|rest| unescape_html(rest.split('"').next().unwrap())).collect()
}

fn build_parameters(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

async fn get_page<ComponentType: Component>(request: WireRequest, with: Value) -> String {
    match PageRenderer::render_page::<ComponentType>(request, build_parameters(with)).await.unwrap() {
        WireResponse::Html(html) => html,
        other => panic!("{other:?}"),
    }
}

fn build_body(snapshot: &str, updates: Value, calls: Value) -> Vec<u8> {
    json!({ "v": 1, "components": [{ "snapshot": snapshot, "updates": updates, "calls": calls }] })
        .to_string()
        .into_bytes()
}

async fn send_update<ComponentType: Component>(request: WireRequest, body: &[u8]) -> Result<Value> {
    match UpdateProcessor::process_update::<ComponentType>(request, body).await? {
        WireResponse::Json(json) => Ok(serde_json::from_str::<Value>(&json).unwrap()["components"][0].clone()),
        other => panic!("{other:?}"),
    }
}

async fn get_status<ComponentType: Component>(request: WireRequest, body: &[u8]) -> u16 {
    let outcome = UpdateProcessor::process_update::<ComponentType>(request, body).await;
    outcome.err().map_or(200, |error| error.get_status())
}

fn read_state(component: &Value) -> Value {
    let snapshot = component["snapshot"].as_str().unwrap();
    serde_json::from_str::<Value>(snapshot.split_once('.').unwrap().1).unwrap()["state"].clone()
}

async fn render_counter() -> String {
    find_snapshots(&get_page::<Counter>(build_request("/counter", ""), json!({ "step": "2" })).await).remove(0)
}

#[tokio::test]
async fn the_page_has_a_document_the_root_attributes_and_the_assets() {
    let html = get_page::<Counter>(build_request("//evil.com/x", "c=4"), json!({})).await;
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains("<title>Counter</title><link rel=\"stylesheet\" href=\"/_rw/1/rw.css\"></head>"));
    assert!(html.contains("<div rw:id=\"") && html.contains("rw:name=\"counter\" rw:on=\"bumped\" rw:snapshot=\""));
    assert!(html.contains("<output>4</output>"), "#[url] is read from the query: {html}");
    assert!(html.contains("data-rw-url=\"/evil.com/x?c=4\" data-rw-csrf=\"tok&quot;en\"></script></body>"));
    // A value that does not fit is ignored.
    assert!(get_page::<Counter>(build_request("/", "c=abc"), json!({})).await.contains("<output>0</output>"));
    assert!(
        matches!(PageRenderer::render_page::<Counter>(build_request("/", ""), build_parameters(json!({ "away": true }))).await, Ok(WireResponse::Redirect(to)) if to == "/away")
    );
}

#[tokio::test]
async fn an_update_round_trips_the_snapshot() {
    let calls = json!([{ "m": "add", "a": ["3"] }, { "e": "bumped", "a": [2] }]);
    let updates = json!([["label", "abcdefgh"], ["count", "1"]]);
    let reply =
        send_update::<Counter>(build_post("/counter", ""), &build_body(&render_counter().await, updates, calls))
            .await
            .unwrap();
    assert_eq!(read_state(&reply), json!({ "count": 6, "step": 2, "label": "abcde" }));
    assert!(reply["html"].as_str().unwrap().contains("<output>6</output>"));
    assert!(!reply["html"].as_str().unwrap().contains("rw:snapshot"));
    assert_eq!(reply["query"], json!({ "c": "6" }));
    assert!(reply.get("dispatch").is_none() && reply.get("redirect").is_none());

    let snapshot = reply["snapshot"].as_str().unwrap();
    let calls = json!([{ "m": "add", "a": [-6] }, { "m": "bump" }]);
    let reply =
        send_update::<Counter>(build_post("/counter", ""), &build_body(snapshot, json!([]), calls)).await.unwrap();
    assert_eq!(reply["query"], json!({ "c": null }), "the default value leaves the URL");
    assert_eq!(reply["dispatch"], json!([{ "event": "bumped", "args": [2], "to": null }]));
}

#[tokio::test]
async fn redirect_and_skip_render_send_no_html() {
    for (method, redirect) in [("leave", json!("/done")), ("quiet", Value::Null)] {
        let calls = json!([{ "m": method }]);
        let reply =
            send_update::<Counter>(build_post("/counter", ""), &build_body(&render_counter().await, json!([]), calls))
                .await
                .unwrap();
        assert!(reply.get("html").is_none());
        assert_eq!(reply["redirect"], redirect);
    }
}

#[tokio::test]
async fn tampered_and_foreign_snapshots_are_refused() {
    let snapshot = render_counter().await;
    let (mac, json) = snapshot.split_once('.').unwrap();
    let flipped = if mac.starts_with('0') { "1" } else { "0" };
    for tampered in [
        format!("{mac}.{}", json.replace("\"count\":0", "\"count\":9")),
        format!("{mac}.{}", json.replace("example.com", "other.com")),
        format!("{flipped}{}", &snapshot[1..]),
        "junk".to_owned(),
    ] {
        assert_ne!(tampered, snapshot);
        assert_eq!(
            get_status::<Counter>(build_post("/counter", ""), &build_body(&tampered, json!([]), json!([]))).await,
            419
        );
    }
    let fine = build_body(&snapshot, json!([]), json!([]));
    assert_eq!(get_status::<Counter>(build_post("/counter", ""), &fine).await, 200);
    assert_eq!(get_status::<Counter>(build_post("/other", ""), &fine).await, 419);
    assert_eq!(get_status::<Counter>(build_post("/counter", "c=1"), &fine).await, 419);
    let elsewhere = WireRequest { host: "other.com".to_owned(), ..build_post("/counter", "") };
    assert_eq!(get_status::<Counter>(elsewhere, &fine).await, 419);
}

#[tokio::test]
async fn cross_site_requests_are_refused() {
    let fine = build_body(&render_counter().await, json!([]), json!([]));
    let on = || build_post("/counter", "");
    assert_eq!(get_status::<Counter>(WireRequest { has_wire_header: false, ..on() }, &fine).await, 403);
    for site in ["cross-site", "same-site", "none"] {
        assert_eq!(get_status::<Counter>(WireRequest { fetch_site: Some(site.to_owned()), ..on() }, &fine).await, 403);
    }
    for (origin, expected) in [("https://evil.example", 403), ("null", 403), ("https://example.com", 200)] {
        assert_eq!(
            get_status::<Counter>(WireRequest { origin: Some(origin.to_owned()), ..on() }, &fine).await,
            expected
        );
    }
}

#[tokio::test]
async fn bad_updates_and_calls_have_their_status() {
    let snapshot = render_counter().await;
    for (updates, calls, expected) in [
        (json!([["step", 9]]), json!([]), 403),
        (json!([["step.x", 9]]), json!([]), 403),
        (json!([["nope", 9]]), json!([]), 404),
        (json!([["count", "x"]]), json!([]), 422),
        (json!([]), json!([{ "m": "nope" }]), 404),
        (json!([]), json!([{ "e": "nope" }]), 404),
        (json!([]), json!([{ "m": "add", "a": ["x"] }]), 422),
        (json!([]), json!([{ "m": "boom" }]), 500),
        (json!([]), json!([{}]), 400),
        (json!([]), json!(vec![json!({ "m": "fix" }); 51]), 413),
        (json!(vec![json!(["label", ""]); 201]), json!([]), 413),
    ] {
        let sent = build_body(&snapshot, updates.clone(), calls.clone());
        assert_eq!(get_status::<Counter>(build_post("/counter", ""), &sent).await, expected, "{updates} {calls}");
    }
    for (sent, expected) in [
        (b"{".to_vec(), 400),
        (json!({ "v": 1, "components": [] }).to_string().into_bytes(), 400),
        (json!({ "v": 2, "components": [{ "snapshot": snapshot }] }).to_string().into_bytes(), 400),
        (json!({ "v": 1, "components": vec![json!({ "snapshot": snapshot }); 51] }).to_string().into_bytes(), 413),
        (vec![b' '; RequestLimits::MAXIMUM_BODY_BYTES + 1], 413),
    ] {
        assert_eq!(get_status::<Counter>(build_post("/counter", ""), &sent).await, expected);
    }
}

#[tokio::test]
async fn nothing_runs_unless_the_whole_batch_is_valid() {
    let snapshot = render_counter().await;
    let sent = json!({ "v": 1, "components": [
        { "snapshot": snapshot, "calls": [{ "m": "mark" }] },
        { "snapshot": "junk", "calls": [] },
    ] });
    assert_eq!(get_status::<Counter>(build_post("/counter", ""), sent.to_string().as_bytes()).await, 419);
    assert_eq!(MARKS.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_route_only_updates_what_it_can_render() {
    let parent = find_snapshots(&get_page::<Parent>(build_request("/counter", ""), json!({})).await).remove(0);
    let sent = build_body(&parent, json!([]), json!([]));
    assert_eq!(get_status::<Counter>(build_post("/counter", ""), &sent).await, 404);
}

#[tokio::test]
async fn validation_errors_stay_in_the_bag() {
    let calls = json!([{ "m": "invalid" }, { "m": "add", "a": [1] }]);
    let reply =
        send_update::<Counter>(build_post("/counter", ""), &build_body(&render_counter().await, json!([]), calls))
            .await
            .unwrap();
    assert_eq!(read_state(&reply)["count"], 1, "the request goes on after the invalid action");
    assert!(reply["html"].as_str().unwrap().contains("Required &lt;b&gt;"));

    let snapshot = reply["snapshot"].as_str().unwrap();
    let reply =
        send_update::<Counter>(build_post("/counter", ""), &build_body(snapshot, json!([]), json!([]))).await.unwrap();
    assert!(reply["html"].as_str().unwrap().contains("Required"));
    let snapshot = reply["snapshot"].as_str().unwrap();
    let fix = json!([{ "m": "fix" }]);
    let reply =
        send_update::<Counter>(build_post("/counter", ""), &build_body(snapshot, json!([]), fix)).await.unwrap();
    assert!(!reply["html"].as_str().unwrap().contains("Required"));
}

#[tokio::test]
async fn children_keep_their_id_and_new_keys_mount() {
    let html = get_page::<Parent>(build_request("/list", ""), json!({ "items": ["1"] })).await;
    let found = find_snapshots(&html);
    assert_eq!(found.len(), 2);
    let id = html.split("<div rw:id=\"").nth(1).unwrap().split('"').next().unwrap();

    let calls = json!([{ "m": "push", "a": ["2"] }]);
    let reply = send_update::<Parent>(build_post("/list", ""), &build_body(&found[0], json!([]), calls)).await.unwrap();
    let html = reply["html"].as_str().unwrap();
    assert!(html.contains(&format!("<div rw:id=\"{id}\" rw:stub></div>")), "{html}");
    assert!(html.contains("<output>2</output>"));
    assert_eq!(find_snapshots(html).len(), 1, "only the new child carries a snapshot");

    // The child mounted during an update is updatable through the parent's route.
    let child = find_snapshots(html).remove(0);
    let calls = json!([{ "m": "add", "a": [1] }]);
    let updated = send_update::<Parent>(build_post("/list", ""), &build_body(&child, json!([]), calls)).await.unwrap();
    assert_eq!(read_state(&updated)["count"], 3);

    // A key that is gone drops out; a child redirecting from `mount` redirects the parent.
    let snapshot = reply["snapshot"].as_str().unwrap();
    let calls = json!([{ "m": "shift" }, { "m": "push", "a": ["away"] }]);
    let reply = send_update::<Parent>(build_post("/list", ""), &build_body(snapshot, json!([]), calls)).await.unwrap();
    assert_eq!(reply["redirect"], "/away");
    assert!(reply.get("html").is_none());

    let twice = PageRenderer::render_page::<Parent>(
        build_request("/list", ""),
        build_parameters(json!({ "items": ["1", "1"] })),
    )
    .await;
    assert_eq!(twice.err().map(|error| error.get_status()), Some(500));
}

#[tokio::test]
async fn the_component_tester_drives_a_component() {
    let mut counter = ComponentTester::<Counter>::mount_component(json!({ "step": 2 })).await;
    counter.call_action("add", json!([5])).await;
    counter.set_property("label", json!("hi")).await;
    assert_eq!(counter.get_state()["count"], 5);
    assert_eq!(counter.get_state()["label"], "hi");
    assert!(counter.get_html().contains("<output>5</output>"));
    counter.call_action("invalid", json!([])).await;
    assert!(counter.get_errors().contains_key("label"));
    counter.call_action("bump", json!([])).await;
    assert_eq!(counter.get_dispatched_events()[0].event, "bumped");
    counter.call_action("leave", json!([])).await;
    assert_eq!(counter.get_redirect(), Some("/done"));
    let parent = ComponentTester::<Parent>::mount_component(json!({ "items": ["1"] })).await;
    assert!(!parent.get_html().contains("rw:snapshot"));
}

#[tokio::test]
async fn configuration_errors_are_named_and_private() {
    let twice = PageRenderer::render_page::<Parent>(
        build_request("/list", ""),
        build_parameters(json!({ "items": ["1", "1"] })),
    );
    let error = twice.await.unwrap_err();
    assert!(matches!(error, WireError::Configuration(ConfigurationError::DuplicateChildKey { .. })), "{error:?}");
    assert_eq!(error.get_public_message(), None);
}
