use super::InputDebouncer;
use crate::dom::{ElementFinder, JavascriptValue};
use crate::models::{ActionCall, EventAttribute};
use crate::requests::{ClientState, RequestSender};
use js_sys::JSON;
use wasm_bindgen::JsCast;
use web_sys::{Element, Event};

/// Turns a DOM event into queued action calls.
pub struct DomEventHandler;

impl DomEventHandler {
    pub fn handle_dom_event(event_name: &str, event: &Event) {
        let Some(target) = event.target().and_then(|target| target.dyn_into::<Element>().ok()) else { return };
        let Some(root) = ElementFinder::find_component_root_element(&target) else { return };
        if event_name == "input" && target.has_attribute("rw:model.live") {
            InputDebouncer::schedule_model_synchronisation(root.clone());
        }
        if event_name == "change" && target.has_attribute("rw:model.blur") {
            ClientState::enqueue_call(&root, None);
        }
        let mut next = Some(target.clone());
        while let Some(element) = next {
            let stops_here = Self::run_element_actions(event_name, event, &target, &element, &root);
            next = if stops_here || element == root { None } else { element.parent_element() };
        }
        RequestSender::send_queued_requests();
    }

    /// Enqueues what `element` declares for this event; true when propagation was stopped.
    fn run_element_actions(
        event_name: &str,
        event: &Event,
        target: &Element,
        element: &Element,
        root: &Element,
    ) -> bool {
        let mut stops_here = false;
        for attribute_name in element.get_attribute_names().iter().filter_map(|name| name.as_string()) {
            let Some(attribute) = EventAttribute::parse_attribute_name(&attribute_name) else { continue };
            if attribute.event_name != event_name {
                continue;
            }
            if event_name == "submit" {
                event.prevent_default();
            }
            if attribute.has_modifier("self") && element != target {
                continue;
            }
            if event_name.starts_with("key") {
                let pressed_key = JavascriptValue::convert_to_text(&JavascriptValue::read_property(event, "key"));
                if !attribute.matches_pressed_key(&pressed_key) {
                    continue;
                }
            }
            if attribute.has_modifier("prevent") {
                event.prevent_default();
            }
            if attribute.has_modifier("stop") {
                event.stop_propagation();
                stops_here = true;
            }
            Self::enqueue_action(root, element.get_attribute(&attribute_name).unwrap_or_default());
        }
        stops_here
    }

    fn enqueue_action(root: &Element, value: String) {
        let parsed = ActionCall::parse_attribute_value(&value)
            .and_then(|call| Some((call.method_name, JSON::parse(&call.arguments_json).ok()?)));
        match parsed {
            Some((method_name, arguments)) => {
                let call = JavascriptValue::build_object(&[("m", method_name.into()), ("a", arguments)]);
                ClientState::enqueue_call(root, Some(call));
            }
            None => web_sys::console::error_2(&"rust-wire: bad action".into(), &value.into()),
        }
    }
}
