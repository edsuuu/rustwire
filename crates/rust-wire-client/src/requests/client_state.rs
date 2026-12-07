use std::cell::RefCell;
use wasm_bindgen::JsValue;
use web_sys::Element;

/// What the client remembers between events.
#[derive(Default)]
pub struct ClientState {
    pub endpoint_url: String,
    pub csrf_token: String,
    pub is_request_in_flight: bool,
    /// Calls waiting per component root.
    queue: Vec<(Element, Vec<JsValue>)>,
}

thread_local!(static CLIENT_STATE: RefCell<ClientState> = RefCell::default());

impl ClientState {
    // Never hold this borrow across a DOM call: removing a focused node fires events synchronously.
    pub fn access_state<Output>(action: impl FnOnce(&mut Self) -> Output) -> Output {
        CLIENT_STATE.with_borrow_mut(action)
    }

    /// Without a call it only asks for the models to be synced.
    pub fn enqueue_call(root: &Element, call: Option<JsValue>) {
        Self::access_state(|state| {
            let position = state.queue.iter().position(|(queued, _)| queued == root).unwrap_or_else(|| {
                state.queue.push((root.clone(), Vec::new()));
                state.queue.len() - 1
            });
            state.queue[position].1.extend(call);
        });
    }

    /// Nothing while a request is in flight.
    pub fn take_next_batch() -> Vec<(Element, Vec<JsValue>)> {
        // The server takes at most 50 components per request.
        Self::access_state(|state| {
            let count = if state.is_request_in_flight { 0 } else { state.queue.len().min(50) };
            state.queue.drain(..count).collect()
        })
    }

    /// Calls queued for a replaced root follow it.
    pub fn replace_queued_root(old_root: &Element, new_root: &Element) {
        Self::access_state(|state| {
            for (queued, _) in state.queue.iter_mut().filter(|(queued, _)| queued == old_root) {
                *queued = new_root.clone();
            }
        });
    }

    /// Drops everything waiting and allows requests again.
    pub fn reset_queue() {
        Self::access_state(|state| {
            state.queue.clear();
            state.is_request_in_flight = false;
        });
    }
}
