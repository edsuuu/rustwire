use serde::Serialize;
use serde_json::Value;

/// A dispatched event, as it is sent to the browser.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DispatchedEvent {
    /// Event name.
    pub event: String,
    /// Arguments for the listeners.
    #[serde(rename = "args")]
    pub arguments: Value,
    /// `None` = every listener, `"self"`, or the name of a component.
    pub to: Option<String>,
}
