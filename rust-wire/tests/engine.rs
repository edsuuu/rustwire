//! The engine through `page` and `update`, with hand-written components.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rust_wire::engine::update_boxed;
use rust_wire::testing::Tester;
use rust_wire::{
    Actions, Args, Component, Ctx, Error, Errors, MAX_BODY, Render, Reply, Req, Result, UpdateFn, escape, page, update,
};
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

    async fn mount(&mut self, cx: &mut Ctx, mut args: Args) -> Result {
        self.step = args.take::<Option<i64>>("step")?.unwrap_or(1);
        if args.take::<Option<bool>>("away")?.unwrap_or(false) {
            cx.redirect("/away");
        }
        Ok(())
    }

    async fn updated(&mut self, _cx: &mut Ctx, path: &str) -> Result {
        if path == "label" {
            self.label.truncate(5);
        }
        Ok(())
    }

    async fn call(&mut self, cx: &mut Ctx, method: &str, mut args: Args) -> Result<bool> {
        match method {
            "add" => self.count += args.take::<i64>("by")?,
            "bump" => cx.dispatch("bumped", (self.step,)),
            "mark" => drop(MARKS.fetch_add(1, Ordering::SeqCst)),
            "invalid" => {
                let errors = Errors::from([("label".to_owned(), vec!["Required <b>".to_owned()])]);
                return Err(Error { status: 422, message: "invalid".to_owned(), source: Some(Box::new(errors)) });
            }
            "fix" => cx.clear_errors(),
            "leave" => cx.redirect("/done"),
            "quiet" => cx.skip_render(),
            "boom" => return Err(Error::http(418, "teapot")),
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

    async fn render(&self, cx: &mut Render, out: &mut String) -> Result {
        let error = cx.error("label").map(escape).unwrap_or_default();
        out.push_str(&format!("<div><output>{}</output><em>{error}</em></div>", self.count));
        Ok(())
    }

    fn find(name: &str, depth: u8) -> Option<UpdateFn> {
        (depth > 0 && name == Self::NAME).then_some(update_boxed::<Self> as UpdateFn)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Parent {
    items: Vec<String>,
}

impl Actions for Parent {
    async fn call(&mut self, _cx: &mut Ctx, method: &str, mut args: Args) -> Result<bool> {
        match method {
            "push" => self.items.push(args.take("item")?),
            "shift" => drop(self.items.remove(0)),
            _ => return Ok(false),
        }
        Ok(true)
    }
}

impl Component for Parent {
    const NAME: &'static str = "parent";

    async fn render(&self, cx: &mut Render, out: &mut String) -> Result {
        out.push_str("<ul>");
        for item in &self.items {
            let params = if item == "away" { json!({ "away": true }) } else { json!({ "count": item }) };
            cx.child::<Counter>(out, item.clone(), params).await?;
        }
        out.push_str("</ul>");
        Ok(())
    }

    fn find(name: &str, depth: u8) -> Option<UpdateFn> {
        if depth == 0 {
            None
        } else if name == Self::NAME {
            Some(update_boxed::<Self>)
        } else {
            Counter::find(name, depth - 1)
        }
    }
}

fn req(path: &str, query: &str) -> Req {
    Req {
        host: "example.com".to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        origin: None,
        fetch_site: None,
        marked: false,
        csrf: "tok\"en".to_owned(),
        assets: "/_rw/1".to_owned(),
        key: vec![1; 32],
        host_request: Arc::new(()),
    }
}

fn post(path: &str, query: &str) -> Req {
    Req { marked: true, fetch_site: Some("same-origin".to_owned()), ..req(path, query) }
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#039;", "'").replace("&amp;", "&")
}

fn snapshots(html: &str) -> Vec<String> {
    html.split("rw:snapshot=\"").skip(1).map(|rest| unescape(rest.split('"').next().unwrap())).collect()
}

fn params(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

async fn get<C: Component>(request: Req, with: Value) -> String {
    match page::<C>(request, params(with)).await.unwrap() {
        Reply::Html(html) => html,
        other => panic!("{other:?}"),
    }
}

fn body(snapshot: &str, updates: Value, calls: Value) -> Vec<u8> {
    json!({ "v": 1, "components": [{ "snapshot": snapshot, "updates": updates, "calls": calls }] })
        .to_string()
        .into_bytes()
}

async fn send<C: Component>(request: Req, body: &[u8]) -> Result<Value> {
    match update::<C>(request, body).await? {
        Reply::Json(json) => Ok(serde_json::from_str::<Value>(&json).unwrap()["components"][0].clone()),
        other => panic!("{other:?}"),
    }
}

async fn status<C: Component>(request: Req, body: &[u8]) -> u16 {
    update::<C>(request, body).await.err().map_or(200, |error| error.status)
}

fn state(component: &Value) -> Value {
    let snapshot = component["snapshot"].as_str().unwrap();
    serde_json::from_str::<Value>(snapshot.split_once('.').unwrap().1).unwrap()["state"].clone()
}

async fn counter() -> String {
    snapshots(&get::<Counter>(req("/counter", ""), json!({ "step": "2" })).await).remove(0)
}

#[tokio::test]
async fn the_page_has_a_document_the_root_attributes_and_the_assets() {
    let html = get::<Counter>(req("//evil.com/x", "c=4"), json!({})).await;
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains("<title>Counter</title><link rel=\"stylesheet\" href=\"/_rw/1/rw.css\"></head>"));
    assert!(html.contains("<div rw:id=\"") && html.contains("rw:name=\"counter\" rw:on=\"bumped\" rw:snapshot=\""));
    assert!(html.contains("<output>4</output>"), "#[url] is read from the query: {html}");
    assert!(html.contains("data-rw-url=\"/evil.com/x?c=4\" data-rw-csrf=\"tok&quot;en\"></script></body>"));
    // A value that does not fit is ignored.
    assert!(get::<Counter>(req("/", "c=abc"), json!({})).await.contains("<output>0</output>"));
    assert!(
        matches!(page::<Counter>(req("/", ""), params(json!({ "away": true }))).await, Ok(Reply::Redirect(to)) if to == "/away")
    );
}

#[tokio::test]
async fn an_update_round_trips_the_snapshot() {
    let calls = json!([{ "m": "add", "a": ["3"] }, { "e": "bumped", "a": [2] }]);
    let updates = json!([["label", "abcdefgh"], ["count", "1"]]);
    let reply = send::<Counter>(post("/counter", ""), &body(&counter().await, updates, calls)).await.unwrap();
    assert_eq!(state(&reply), json!({ "count": 6, "step": 2, "label": "abcde" }));
    assert!(reply["html"].as_str().unwrap().contains("<output>6</output>"));
    assert!(!reply["html"].as_str().unwrap().contains("rw:snapshot"));
    assert_eq!(reply["query"], json!({ "c": "6" }));
    assert!(reply.get("dispatch").is_none() && reply.get("redirect").is_none());

    let snapshot = reply["snapshot"].as_str().unwrap();
    let calls = json!([{ "m": "add", "a": [-6] }, { "m": "bump" }]);
    let reply = send::<Counter>(post("/counter", ""), &body(snapshot, json!([]), calls)).await.unwrap();
    assert_eq!(reply["query"], json!({ "c": null }), "the default value leaves the URL");
    assert_eq!(reply["dispatch"], json!([{ "event": "bumped", "args": [2], "to": null }]));
}

#[tokio::test]
async fn redirect_and_skip_render_send_no_html() {
    for (method, redirect) in [("leave", json!("/done")), ("quiet", Value::Null)] {
        let calls = json!([{ "m": method }]);
        let reply = send::<Counter>(post("/counter", ""), &body(&counter().await, json!([]), calls)).await.unwrap();
        assert!(reply.get("html").is_none());
        assert_eq!(reply["redirect"], redirect);
    }
}

#[tokio::test]
async fn tampered_and_foreign_snapshots_are_refused() {
    let snapshot = counter().await;
    let (mac, json) = snapshot.split_once('.').unwrap();
    let flipped = if mac.starts_with('0') { "1" } else { "0" };
    for tampered in [
        format!("{mac}.{}", json.replace("\"count\":0", "\"count\":9")),
        format!("{mac}.{}", json.replace("example.com", "other.com")),
        format!("{flipped}{}", &snapshot[1..]),
        "junk".to_owned(),
    ] {
        assert_ne!(tampered, snapshot);
        assert_eq!(status::<Counter>(post("/counter", ""), &body(&tampered, json!([]), json!([]))).await, 419);
    }
    let fine = body(&snapshot, json!([]), json!([]));
    assert_eq!(status::<Counter>(post("/counter", ""), &fine).await, 200);
    assert_eq!(status::<Counter>(post("/other", ""), &fine).await, 419);
    assert_eq!(status::<Counter>(post("/counter", "c=1"), &fine).await, 419);
    let elsewhere = Req { host: "other.com".to_owned(), ..post("/counter", "") };
    assert_eq!(status::<Counter>(elsewhere, &fine).await, 419);
}

#[tokio::test]
async fn cross_site_requests_are_refused() {
    let fine = body(&counter().await, json!([]), json!([]));
    let on = || post("/counter", "");
    assert_eq!(status::<Counter>(Req { marked: false, ..on() }, &fine).await, 403);
    for site in ["cross-site", "same-site", "none"] {
        assert_eq!(status::<Counter>(Req { fetch_site: Some(site.to_owned()), ..on() }, &fine).await, 403);
    }
    for (origin, expected) in [("https://evil.example", 403), ("null", 403), ("https://example.com", 200)] {
        assert_eq!(status::<Counter>(Req { origin: Some(origin.to_owned()), ..on() }, &fine).await, expected);
    }
}

#[tokio::test]
async fn bad_updates_and_calls_have_their_status() {
    let snapshot = counter().await;
    for (updates, calls, expected) in [
        (json!([["step", 9]]), json!([]), 403),
        (json!([["step.x", 9]]), json!([]), 403),
        (json!([["nope", 9]]), json!([]), 404),
        (json!([["count", "x"]]), json!([]), 422),
        (json!([]), json!([{ "m": "nope" }]), 404),
        (json!([]), json!([{ "e": "nope" }]), 404),
        (json!([]), json!([{ "m": "add", "a": ["x"] }]), 422),
        (json!([]), json!([{ "m": "boom" }]), 418),
        (json!([]), json!([{}]), 400),
        (json!([]), json!(vec![json!({ "m": "fix" }); 51]), 413),
        (json!(vec![json!(["label", ""]); 201]), json!([]), 413),
    ] {
        let sent = body(&snapshot, updates.clone(), calls.clone());
        assert_eq!(status::<Counter>(post("/counter", ""), &sent).await, expected, "{updates} {calls}");
    }
    for (sent, expected) in [
        (b"{".to_vec(), 400),
        (json!({ "v": 1, "components": [] }).to_string().into_bytes(), 400),
        (json!({ "v": 2, "components": [{ "snapshot": snapshot }] }).to_string().into_bytes(), 400),
        (json!({ "v": 1, "components": vec![json!({ "snapshot": snapshot }); 51] }).to_string().into_bytes(), 413),
        (vec![b' '; MAX_BODY + 1], 413),
    ] {
        assert_eq!(status::<Counter>(post("/counter", ""), &sent).await, expected);
    }
}

#[tokio::test]
async fn nothing_runs_unless_the_whole_batch_is_valid() {
    let snapshot = counter().await;
    let sent = json!({ "v": 1, "components": [
        { "snapshot": snapshot, "calls": [{ "m": "mark" }] },
        { "snapshot": "junk", "calls": [] },
    ] });
    assert_eq!(status::<Counter>(post("/counter", ""), sent.to_string().as_bytes()).await, 419);
    assert_eq!(MARKS.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_route_only_updates_what_it_can_render() {
    let parent = snapshots(&get::<Parent>(req("/counter", ""), json!({})).await).remove(0);
    let sent = body(&parent, json!([]), json!([]));
    assert_eq!(status::<Counter>(post("/counter", ""), &sent).await, 404);
}

#[tokio::test]
async fn validation_errors_stay_in_the_bag() {
    let calls = json!([{ "m": "invalid" }, { "m": "add", "a": [1] }]);
    let reply = send::<Counter>(post("/counter", ""), &body(&counter().await, json!([]), calls)).await.unwrap();
    assert_eq!(state(&reply)["count"], 1, "the request goes on after the invalid action");
    assert!(reply["html"].as_str().unwrap().contains("Required &lt;b&gt;"));

    let snapshot = reply["snapshot"].as_str().unwrap();
    let reply = send::<Counter>(post("/counter", ""), &body(snapshot, json!([]), json!([]))).await.unwrap();
    assert!(reply["html"].as_str().unwrap().contains("Required"));
    let snapshot = reply["snapshot"].as_str().unwrap();
    let fix = json!([{ "m": "fix" }]);
    let reply = send::<Counter>(post("/counter", ""), &body(snapshot, json!([]), fix)).await.unwrap();
    assert!(!reply["html"].as_str().unwrap().contains("Required"));
}

#[tokio::test]
async fn children_keep_their_id_and_new_keys_mount() {
    let html = get::<Parent>(req("/list", ""), json!({ "items": ["1"] })).await;
    let found = snapshots(&html);
    assert_eq!(found.len(), 2);
    let id = html.split("<div rw:id=\"").nth(1).unwrap().split('"').next().unwrap();

    let calls = json!([{ "m": "push", "a": ["2"] }]);
    let reply = send::<Parent>(post("/list", ""), &body(&found[0], json!([]), calls)).await.unwrap();
    let html = reply["html"].as_str().unwrap();
    assert!(html.contains(&format!("<div rw:id=\"{id}\" rw:stub></div>")), "{html}");
    assert!(html.contains("<output>2</output>"));
    assert_eq!(snapshots(html).len(), 1, "only the new child carries a snapshot");

    // The child mounted during an update is updatable through the parent's route.
    let child = snapshots(html).remove(0);
    let calls = json!([{ "m": "add", "a": [1] }]);
    let updated = send::<Parent>(post("/list", ""), &body(&child, json!([]), calls)).await.unwrap();
    assert_eq!(state(&updated)["count"], 3);

    // A key that is gone drops out; a child redirecting from `mount` redirects the parent.
    let snapshot = reply["snapshot"].as_str().unwrap();
    let calls = json!([{ "m": "shift" }, { "m": "push", "a": ["away"] }]);
    let reply = send::<Parent>(post("/list", ""), &body(snapshot, json!([]), calls)).await.unwrap();
    assert_eq!(reply["redirect"], "/away");
    assert!(reply.get("html").is_none());

    let twice = page::<Parent>(req("/list", ""), params(json!({ "items": ["1", "1"] }))).await;
    assert_eq!(twice.err().map(|error| error.status), Some(500));
}

#[tokio::test]
async fn the_tester_drives_a_component() {
    let mut counter = Tester::<Counter>::mount(json!({ "step": 2 })).await;
    counter.call("add", json!([5])).await;
    counter.set("label", json!("hi")).await;
    assert_eq!(counter.state()["count"], 5);
    assert_eq!(counter.state()["label"], "hi");
    assert!(counter.html().contains("<output>5</output>"));
    counter.call("invalid", json!([])).await;
    assert!(counter.errors().contains_key("label"));
    counter.call("bump", json!([])).await;
    assert_eq!(counter.dispatched()[0].event, "bumped");
    counter.call("leave", json!([])).await;
    assert_eq!(counter.redirect(), Some("/done"));
    let parent = Tester::<Parent>::mount(json!({ "items": ["1"] })).await;
    assert!(!parent.html().contains("rw:snapshot"));
}
