use super::DomEventHandler;
use crate::dom::{Browser, ComponentRoot};
use crate::requests::ClientState;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use web_sys::Event;

/// Starts the client on a page that loads it.
pub struct EventListenerRegistry;

impl EventListenerRegistry {
    pub fn start_client() {
        let Ok(Some(script)) = Browser::find_document().query_selector("script[data-rw-url]") else { return };
        ClientState::access_state(|state| {
            state.endpoint_url = script.get_attribute("data-rw-url").unwrap_or_default();
            state.csrf_token = script.get_attribute("data-rw-csrf").unwrap_or_default();
        });
        ComponentRoot::adopt_new_snapshots();
        Self::register_document_listeners();
    }

    fn register_document_listeners() {
        for (dom_event_name, event_name) in [
            ("click", "click"),
            ("submit", "submit"),
            ("input", "input"),
            ("change", "change"),
            ("keydown", "keydown"),
            ("keyup", "keyup"),
            ("focusin", "focus"),
            ("focusout", "blur"),
        ] {
            let listener = Closure::<dyn FnMut(Event)>::new(move |event| {
                DomEventHandler::handle_dom_event(event_name, &event);
            });
            let _ = Browser::find_document()
                .add_event_listener_with_callback(dom_event_name, listener.as_ref().unchecked_ref());
            listener.forget();
        }
    }
}
