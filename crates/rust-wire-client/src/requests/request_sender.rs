use super::{ClientState, ComponentRequest, ResponseApplier};
use crate::dom::{Browser, JavascriptValue};
use js_sys::{Array, JSON};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};

/// Posts the queued calls to the server.
pub struct RequestSender;

impl RequestSender {
    /// Sends everything queued, unless a request is already in flight.
    pub fn send_queued_requests() {
        let batch = ClientState::take_next_batch();
        if batch.is_empty() {
            return;
        }
        let payloads = Array::new();
        let mut requests = Vec::new();
        for (root, calls) in batch {
            let Some((request, payload)) = ComponentRequest::build_component_request(root, calls) else { continue };
            payloads.push(&payload);
            requests.push(request);
        }
        if requests.is_empty() {
            return Self::send_queued_requests();
        }
        ClientState::access_state(|state| state.is_request_in_flight = true);
        let body = JavascriptValue::build_object(&[("v", 1.into()), ("components", payloads.into())]);
        spawn_local(async move {
            match Self::post_request_body(&body).await {
                Ok((200, text)) => {
                    match JSON::parse(&text).map(|json| JavascriptValue::read_property(&json, "components")) {
                        Ok(components) if Array::is_array(&components) => {
                            ResponseApplier::apply_server_response(requests, &Array::from(&components));
                        }
                        _ => ResponseApplier::handle_failed_request(requests, 200, &text),
                    }
                }
                Ok((419, _)) => drop(Browser::find_window().location().reload()),
                Ok((status, text)) => ResponseApplier::handle_failed_request(requests, status, &text),
                Err(error) => ResponseApplier::handle_failed_request(requests, 0, &format!("{error:?}")),
            }
        });
    }

    /// The response status and text.
    async fn post_request_body(body: &JsValue) -> Result<(u16, String), JsValue> {
        let (url, csrf_token) =
            ClientState::access_state(|state| (state.endpoint_url.clone(), state.csrf_token.clone()));
        let headers =
            JavascriptValue::build_object(&[("Content-Type", "application/json".into()), ("X-RW", "1".into())]);
        if !csrf_token.is_empty() {
            JavascriptValue::write_property(&headers, "X-CSRF-TOKEN", csrf_token);
        }
        let options = web_sys::RequestInit::new();
        options.set_method("POST");
        options.set_headers(&headers);
        options.set_credentials(web_sys::RequestCredentials::SameOrigin);
        options.set_body(&JSON::stringify(body)?.into());
        let response: web_sys::Response =
            JsFuture::from(Browser::find_window().fetch_with_str_and_init(&url, &options)).await?.dyn_into()?;
        let text = JsFuture::from(response.text()?).await?;
        Ok((response.status(), text.as_string().unwrap_or_default()))
    }
}
