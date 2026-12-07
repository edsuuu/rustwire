use crate::dom::{Browser, JavascriptValue};
use crate::requests::{ClientState, RequestSender};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use web_sys::Element;

/// Delays the synchronisation of `rw:model.live`.
pub struct InputDebouncer;

impl InputDebouncer {
    /// 150 ms after the last keystroke. Superseded timers fire and find a newer generation.
    pub fn schedule_model_synchronisation(root: Element) {
        let generation = JavascriptValue::read_property(&root, "__rwTimer").as_f64().unwrap_or(0.0) + 1.0;
        JavascriptValue::write_property(&root, "__rwTimer", generation);
        let later = Closure::once_into_js(move || {
            if JavascriptValue::read_property(&root, "__rwTimer").as_f64() == Some(generation) {
                ClientState::enqueue_call(&root, None);
                RequestSender::send_queued_requests();
            }
        });
        let _ =
            Browser::find_window().set_timeout_with_callback_and_timeout_and_arguments_0(later.unchecked_ref(), 150);
    }
}
