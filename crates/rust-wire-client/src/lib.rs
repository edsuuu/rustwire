//! The browser side of rust-wire.

mod dom;
mod events;
mod models;
mod requests;

use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen(start)]
pub fn start() {
    events::EventListenerRegistry::start_client();
}
