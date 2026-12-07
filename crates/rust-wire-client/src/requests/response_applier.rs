use super::{ClientState, ComponentRequest, RequestSender};
use crate::dom::{Browser, ComponentRoot, DomMorpher, JavascriptValue, ModelElement};
use crate::events::DispatchedEventDeliverer;
use js_sys::Array;
use web_sys::Element;

/// Brings the page up to date with what the server answered.
pub struct ResponseApplier;

impl ResponseApplier {
    pub fn apply_server_response(mut requests: Vec<ComponentRequest>, components: &Array) {
        Self::remove_loading_states(&requests);
        let redirect =
            components.iter().find_map(|component| JavascriptValue::read_property(&component, "redirect").as_string());
        if let Some(url) = redirect {
            let _ = Browser::find_window().location().assign(&url);
            return ClientState::reset_queue();
        }
        // What the user changed while the request was out is theirs. Read before the morph, which may
        // itself change a value.
        let edited = Self::find_edited_elements(&requests);
        // The request stays in flight while the DOM changes, so events fired by it only queue.
        for (request, component) in requests.iter_mut().zip(components.iter()) {
            let html = JavascriptValue::read_property(&component, "html").as_string();
            if let Some(root) = html.and_then(|html| DomMorpher::morph_component_root(&request.root, &html)) {
                ClientState::replace_queued_root(&request.root, &root);
                request.root = root;
            }
            ComponentRoot::write_snapshot(&request.root, JavascriptValue::read_property(&component, "snapshot"));
        }
        ComponentRoot::adopt_new_snapshots();
        for (request, component) in requests.iter().zip(components.iter()) {
            ComponentRoot::fill_model_elements(&request.root, &edited);
            Browser::replace_query_string(&JavascriptValue::read_property(&component, "query"));
            let dispatched = JavascriptValue::read_property(&component, "dispatch");
            if Array::is_array(&dispatched) {
                for dispatch in Array::from(&dispatched).iter() {
                    DispatchedEventDeliverer::deliver_dispatched_event(&request.root, &dispatch);
                }
            }
        }
        ClientState::access_state(|state| state.is_request_in_flight = false);
        RequestSender::send_queued_requests();
    }

    pub fn handle_failed_request(requests: Vec<ComponentRequest>, status: u16, body: &str) {
        Self::remove_loading_states(&requests);
        web_sys::console::error_3(&"rust-wire: update failed".into(), &status.into(), &body.into());
        let detail = JavascriptValue::build_object(&[("status", status.into()), ("body", body.into())]);
        Browser::emit_window_event("rw:error", &detail);
        ClientState::reset_queue();
    }

    // Done before the morph, so that whatever the server renders wins.
    fn remove_loading_states(requests: &[ComponentRequest]) {
        for request in requests {
            request.loading_state.remove_loading_state();
        }
    }

    fn find_edited_elements(requests: &[ComponentRequest]) -> Vec<Element> {
        requests
            .iter()
            .flat_map(|request| &request.sent_values)
            .filter(|(element, sent)| ModelElement::read_model_value(element) != *sent)
            .map(|(element, _)| element.clone())
            .collect()
    }
}
