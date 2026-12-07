//! What the macros generate. Rendering a whole component needs the engine, tested elsewhere.

use rust_wire::{Actions, Args, Component, Ctx};
use serde::{Deserialize, Serialize};
use serde_json::json;

rust_wire::template!(fn page(n: usize, items: &[&str]), "tests/views/page.rw");
rust_wire::template!(pub fn echo(title: &str, body: &str), "tests/views/echo.rw");

#[test]
fn template_functions() {
    assert_eq!(page(0, &[]), "<ul>\n<li>none</li>\n\n</ul>\n");
    assert_eq!(page(1, &["<b>"]), "<ul>\n<li>one</li>\n<li>0 &lt;b&gt;</li>\n</ul>\n");
    assert_eq!(page(2, &["a", "b"]), "<ul>\n<li>many</li>\n<li>0 a</li><li>1 b</li>\n</ul>\n");
    assert_eq!(echo("\"'&", "<i>"), "<p title=\"&quot;&#039;&amp;\"><i> a@b.com @if(x)</p>");
}

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(view = "tests/views/counter.rw", title = "Counter", layout = echo)]
struct Counter {
    #[url]
    count: i64,
    #[url(alias = "q")]
    r#type: String,
    #[locked]
    step: i64,
    #[serde(default)]
    label: String,
    log: Vec<String>,
}

#[rust_wire::actions]
impl Counter {
    pub fn mount(&mut self, cx: &mut Ctx, step: Option<i64>) {
        self.step = step.unwrap_or(1);
        cx.add_error("mounted", "yes");
    }

    #[on("bump")]
    #[on("poke")]
    pub fn add(&mut self, args: i64, cx: &mut Ctx) {
        self.count += args;
        cx.dispatch("added", (self.count,));
    }

    pub async fn save(&mut self) -> rust_wire::Result {
        let step: i64 = self.label.parse()?;
        self.step = step;
        Ok(())
    }

    pub fn updated(&mut self, path: &str) {
        self.log.push(path.to_owned());
    }

    pub fn updated_label(&mut self, cx: &mut Ctx) -> Result<(), std::fmt::Error> {
        cx.add_error("label", "changed");
        Ok(())
    }

    #[allow(dead_code)]
    fn secret(&mut self) {
        self.count = -1;
    }

    #[cfg(any())]
    pub fn gone(&mut self) {}
}

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(inline = "<li>{{ self.n }}</li>", name = "todo-row")]
struct Row {
    n: String,
}

#[rust_wire::actions]
impl Row {}

#[test]
fn component_facts() {
    assert_eq!(Counter::NAME, "counter");
    assert_eq!(Counter::TITLE, "Counter");
    assert_eq!(Counter::LOCKED, ["step"]);
    assert_eq!(Counter::URL, [("count", "count"), ("type", "q")]);
    assert_eq!(Counter::LISTENERS, [("bump", "add"), ("poke", "add")]);
    assert_eq!(Row::NAME, "todo-row");
    assert!(Row::LISTENERS.is_empty());
    assert_eq!(<Counter as Component>::layout("t", "b"), echo("t", "b"));
    assert!(Row::layout("", "b").starts_with("<!doctype html>"));

    assert!(Counter::find("counter", 8).is_some());
    assert!(Counter::find("todo-row", 2).is_some());
    assert!(Counter::find("todo-row", 1).is_none());
    assert!(Counter::find("counter", 0).is_none());
    assert!(Row::find("counter", 8).is_none());
}

#[tokio::test]
async fn actions() {
    let (mut counter, mut cx) = (Counter::default(), Ctx::detached());
    Actions::mount(&mut counter, &mut cx, Args::new(json!({ "step": "3" }))).await.unwrap();
    assert_eq!(counter.step, 3);
    assert!(cx.errors().contains_key("mounted"));

    assert!(Actions::call(&mut counter, &mut cx, "add", Args::new(json!(["5"]))).await.unwrap());
    assert_eq!(counter.count, 5);
    let bad = Actions::call(&mut counter, &mut cx, "add", Args::new(json!(["x"]))).await;
    assert_eq!(bad.unwrap_err().status, 422);
    for method in ["secret", "mount", "updated", "updated_label", "gone", "nope"] {
        assert!(!Actions::call(&mut counter, &mut cx, method, Args::new(json!([]))).await.unwrap(), "{method}");
    }
    assert_eq!(counter.count, 5);

    assert_eq!(Actions::call(&mut counter, &mut cx, "save", Args::new(json!([]))).await.unwrap_err().status, 500);
    counter.label = "7".into();
    assert!(Actions::call(&mut counter, &mut cx, "save", Args::new(json!([]))).await.unwrap());
    assert_eq!(counter.step, 7);

    cx.clear_errors();
    Actions::updated(&mut counter, &mut cx, "count").await.unwrap();
    assert!(!cx.has_errors());
    Actions::updated(&mut counter, &mut cx, "label.0").await.unwrap();
    assert!(cx.errors().contains_key("label"));
    assert_eq!(counter.log, ["count", "label.0"]);
}
