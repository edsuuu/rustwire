//! What the macros generate. Rendering a whole component needs the engine, tested elsewhere.

use rust_wire::{ActionArguments, Actions, Component, ComponentContext};
use serde::{Deserialize, Serialize};
use serde_json::json;

rust_wire::template!(fn render_list(count: usize, items: &[&str]), "tests/views/page.rw");
rust_wire::template!(pub fn render_echo(title: &str, body: &str), "tests/views/echo.rw");

#[test]
fn template_functions() {
    assert_eq!(render_list(0, &[]), "<ul>\n<li>none</li>\n\n</ul>\n");
    assert_eq!(render_list(1, &["<b>"]), "<ul>\n<li>one</li>\n<li>0 &lt;b&gt;</li>\n</ul>\n");
    assert_eq!(render_list(2, &["a", "b"]), "<ul>\n<li>many</li>\n<li>0 a</li><li>1 b</li>\n</ul>\n");
    assert_eq!(render_echo("\"'&", "<i>"), "<p title=\"&quot;&#039;&amp;\"><i> a@b.com @if(x)</p>");
}

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(view = "tests/views/counter.rw", title = "Counter", layout = render_echo)]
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
    pub fn mount(&mut self, context: &mut ComponentContext, step: Option<i64>) {
        self.step = step.unwrap_or(1);
        context.add_error("mounted", "yes");
    }

    #[on("bump")]
    #[on("poke")]
    pub fn add(&mut self, arguments: i64, context: &mut ComponentContext) {
        self.count += arguments;
        context.dispatch("added", (self.count,));
    }

    pub async fn save(&mut self) -> rust_wire::Result {
        let step: i64 = self.label.parse()?;
        self.step = step;
        Ok(())
    }

    pub fn updated(&mut self, path: &str) {
        self.log.push(path.to_owned());
    }

    pub fn updated_label(&mut self, context: &mut ComponentContext) -> Result<(), std::fmt::Error> {
        context.add_error("label", "changed");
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
#[rw(inline = "<li>{{ self.label }}</li>", name = "todo-row")]
struct Row {
    label: String,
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
    assert_eq!(<Counter as Component>::wrap_in_layout("t", "b"), render_echo("t", "b"));
    assert!(Row::wrap_in_layout("", "b").starts_with("<!doctype html>"));

    assert!(Counter::find_update_handler("counter", 8).is_some());
    assert!(Counter::find_update_handler("todo-row", 2).is_some());
    assert!(Counter::find_update_handler("todo-row", 1).is_none());
    assert!(Counter::find_update_handler("counter", 0).is_none());
    assert!(Row::find_update_handler("counter", 8).is_none());
}

#[tokio::test]
async fn generated_actions() {
    let (mut counter, mut context) = (Counter::default(), ComponentContext::create_detached());
    Actions::mount_component(&mut counter, &mut context, ActionArguments::new(json!({ "step": "3" }))).await.unwrap();
    assert_eq!(counter.step, 3);
    assert!(context.get_errors().contains_key("mounted"));

    assert!(Actions::call_action(&mut counter, &mut context, "add", ActionArguments::new(json!(["5"]))).await.unwrap());
    assert_eq!(counter.count, 5);
    let bad = Actions::call_action(&mut counter, &mut context, "add", ActionArguments::new(json!(["x"]))).await;
    assert_eq!(bad.unwrap_err().get_status(), 422);
    for method in ["secret", "mount", "updated", "updated_label", "gone", "nope"] {
        assert!(
            !Actions::call_action(&mut counter, &mut context, method, ActionArguments::new(json!([]))).await.unwrap(),
            "{method}"
        );
    }
    assert_eq!(counter.count, 5);

    assert_eq!(
        Actions::call_action(&mut counter, &mut context, "save", ActionArguments::new(json!([])))
            .await
            .unwrap_err()
            .get_status(),
        500
    );
    counter.label = "7".into();
    assert!(Actions::call_action(&mut counter, &mut context, "save", ActionArguments::new(json!([]))).await.unwrap());
    assert_eq!(counter.step, 7);

    context.clear_errors();
    Actions::run_updated_hooks(&mut counter, &mut context, "count").await.unwrap();
    assert!(!context.has_errors());
    Actions::run_updated_hooks(&mut counter, &mut context, "label.0").await.unwrap();
    assert!(context.get_errors().contains_key("label"));
    assert_eq!(counter.log, ["count", "label.0"]);
}
