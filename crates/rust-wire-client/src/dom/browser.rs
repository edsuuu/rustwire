use super::JavascriptValue;
use crate::models::QueryString;
use js_sys::Object;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Document, Window};

/// The window the client runs in.
pub struct Browser;

impl Browser {
    pub fn find_window() -> Window {
        web_sys::window().expect("window")
    }

    pub fn find_document() -> Document {
        Self::find_window().document().expect("document")
    }

    pub fn emit_window_event(name: &str, detail: &JsValue) {
        let options = web_sys::CustomEventInit::new();
        options.set_detail(detail);
        if let Ok(event) = web_sys::CustomEvent::new_with_event_init_dict(name, &options) {
            let _ = Self::find_window().dispatch_event(&event);
        }
    }

    /// Applies the server's query changes to the address bar without adding a history entry.
    pub fn replace_query_string(changes: &JsValue) {
        if !changes.is_object() {
            return;
        }
        let encode = |text: &str| String::from(js_sys::encode_uri_component(text));
        let changes: Vec<_> = Object::keys(changes.unchecked_ref::<Object>())
            .iter()
            .filter_map(|key| key.as_string())
            .map(|key| {
                let value = JavascriptValue::read_property(changes, &key).as_string();
                (encode(&key), value.map(|value| encode(&value)))
            })
            .collect();
        let location = Self::find_window().location();
        let query = QueryString::merge_changes(&location.search().unwrap_or_default(), &changes);
        let url = location.pathname().unwrap_or_default() + &query + &location.hash().unwrap_or_default();
        if let Ok(history) = Self::find_window().history() {
            let state = history.state().unwrap_or(JsValue::NULL);
            let _ = history.replace_state_with_url(&state, "", Some(&url));
        }
    }
}
