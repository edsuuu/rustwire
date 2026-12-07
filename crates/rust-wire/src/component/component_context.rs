use std::any::{Any, type_name};
use std::sync::Arc;

use serde::Serialize;
use serde_json::{Value, json};

use crate::{ComponentError, DispatchedEvent, Errors, Result, WireError};

/// What an action, a hook or `mount` can do besides changing the component's state.
pub struct ComponentContext {
    id: String,
    host_request: Arc<dyn Any + Send + Sync>,
    pub(crate) errors: Errors,
    pub(crate) dispatched_events: Vec<DispatchedEvent>,
    pub(crate) redirect: Option<String>,
    pub(crate) skips_render: bool,
}

impl ComponentContext {
    pub(crate) fn new(id: String, host_request: Arc<dyn Any + Send + Sync>, errors: Errors) -> Self {
        Self { id, host_request, errors, dispatched_events: Vec::new(), redirect: None, skips_render: false }
    }

    /// A context with no request, for unit tests of macro output.
    #[doc(hidden)]
    pub fn create_detached() -> Self {
        Self::new(String::new(), Arc::new(()), Errors::new())
    }

    /// Validation failures fill the error bag; every other error stops the request.
    pub(crate) fn absorb_validation_failure(&mut self, outcome: Result) -> Result {
        match outcome {
            Err(WireError::Component(ComponentError::ValidationFailed { errors })) => {
                self.errors.extend(errors);
                Ok(())
            }
            other => other,
        }
    }

    /// The component's id.
    pub fn get_id(&self) -> &str {
        &self.id
    }

    /// The adapter's request: `http::request::Parts` on axum, `laravel::http::Request` on laravel.
    ///
    /// # Panics
    ///
    /// When `RequestType` is not the type the adapter keeps.
    pub fn get_host_request<RequestType: Any>(&self) -> &RequestType {
        self.host_request.downcast_ref().unwrap_or_else(|| {
            let requested = type_name::<RequestType>();
            panic!("`context.get_host_request::<{requested}>()`: the host request is of another type")
        })
    }

    /// Sends `event` to every listener of the page.
    pub fn dispatch(&mut self, event: &str, arguments: impl Serialize) {
        self.record_event(event, arguments, None);
    }

    /// Sends `event` to the listeners of the components called `component`.
    pub fn dispatch_to(&mut self, component: &str, event: &str, arguments: impl Serialize) {
        self.record_event(event, arguments, Some(component));
    }

    /// Sends `event` to this component only.
    pub fn dispatch_self(&mut self, event: &str, arguments: impl Serialize) {
        self.record_event(event, arguments, Some("self"));
    }

    fn record_event(&mut self, event: &str, arguments: impl Serialize, to: Option<&str>) {
        let arguments = match serde_json::to_value(arguments) {
            Ok(Value::Null) | Err(_) => json!([]),
            Ok(arguments) => arguments,
        };
        self.dispatched_events.push(DispatchedEvent { event: event.to_owned(), arguments, to: to.map(str::to_owned) });
    }

    /// Takes the browser to `url`.
    pub fn redirect(&mut self, url: impl Into<String>) {
        self.redirect = Some(url.into());
    }

    /// Leaves the DOM as it is after this request.
    pub fn skip_render(&mut self) {
        self.skips_render = true;
    }

    /// Adds a message to the errors of `field`.
    pub fn add_error(&mut self, field: &str, message: impl Into<String>) {
        self.errors.entry(field.to_owned()).or_default().push(message.into());
    }

    /// Replaces every error.
    pub fn set_errors(&mut self, errors: Errors) {
        self.errors = errors;
    }

    /// Removes every error.
    pub fn clear_errors(&mut self) {
        self.errors.clear();
    }

    /// The current errors.
    pub fn get_errors(&self) -> &Errors {
        &self.errors
    }

    /// Whether there is any error.
    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dispatch_and_errors() {
        let mut context = ComponentContext::create_detached();
        context.dispatch("first", ());
        context.dispatch_self("second", (1,));
        assert_eq!(context.dispatched_events[0].arguments, json!([]));
        assert_eq!(context.dispatched_events[1].to.as_deref(), Some("self"));
        context.add_error("field", "message");
        assert!(context.has_errors());
    }
}
