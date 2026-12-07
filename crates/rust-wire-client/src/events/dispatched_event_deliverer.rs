use crate::dom::{Browser, ElementFinder, JavascriptValue};
use crate::requests::ClientState;
use wasm_bindgen::JsValue;
use web_sys::Element;

/// Hands an event dispatched by the server to its listeners.
pub struct DispatchedEventDeliverer;

impl DispatchedEventDeliverer {
    pub fn deliver_dispatched_event(origin: &Element, dispatch: &JsValue) {
        let event_name = JavascriptValue::convert_to_text(&JavascriptValue::read_property(dispatch, "event"));
        let arguments = JavascriptValue::read_property(dispatch, "args");
        let recipient = JavascriptValue::read_property(dispatch, "to").as_string();
        // ponytail: no loop guard for listeners that re-dispatch
        for target in ElementFinder::find_elements_in_page("[rw\\:on]") {
            let listens = target.get_attribute("rw:on").unwrap_or_default().split(',').any(|name| name == event_name);
            let is_addressed = match recipient.as_deref() {
                None => true,
                Some("self") => target == *origin,
                component_name => target.get_attribute("rw:name").as_deref() == component_name,
            };
            if listens && is_addressed {
                let call =
                    JavascriptValue::build_object(&[("e", event_name.as_str().into()), ("a", arguments.clone())]);
                ClientState::enqueue_call(&target, Some(call));
            }
        }
        Browser::emit_window_event(&event_name, &arguments);
    }
}
