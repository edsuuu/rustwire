use crate::dom::{ComponentRoot, ElementFinder, JavascriptValue, LoadingState, ModelElement};
use crate::models::ModelValue;
use js_sys::Array;
use wasm_bindgen::JsValue;
use web_sys::Element;

/// One component of the request in flight.
pub struct ComponentRequest {
    pub root: Element,
    /// Model values as they were when the request was built.
    pub sent_values: Vec<(Element, Option<ModelValue>)>,
    pub loading_state: LoadingState,
}

impl ComponentRequest {
    /// The request and its payload; `None` when there is nothing to send for this component.
    pub fn build_component_request(root: Element, calls: Vec<JsValue>) -> Option<(Self, JsValue)> {
        let snapshot = ComponentRoot::read_snapshot(&root).filter(|_| root.is_connected())?;
        let state = ComponentRoot::read_state(&root);
        let updates = Array::new();
        let mut sent_values = Vec::new();
        for element in ElementFinder::find_owned_elements(&root, ModelElement::SELECTOR) {
            let value = ModelElement::read_model_value(&element);
            if let (Some(path), Some(value)) = (ModelElement::read_model_path(&element), &value)
                && value.differs_from_state(&ComponentRoot::read_state_value(&state, &path))
            {
                updates.push(&Array::of2(&path.into(), &Self::convert_to_javascript(value)));
            }
            sent_values.push((element, value));
        }
        if calls.is_empty() && updates.length() == 0 {
            return None;
        }
        let loading_state = LoadingState::show_loading_state(&root, !calls.is_empty());
        let payload = JavascriptValue::build_object(&[
            ("snapshot", snapshot.into()),
            ("updates", updates.into()),
            ("calls", calls.into_iter().collect::<Array>().into()),
        ]);
        Some((Self { root, sent_values, loading_state }, payload))
    }

    fn convert_to_javascript(value: &ModelValue) -> JsValue {
        match value {
            ModelValue::Null => JsValue::NULL,
            ModelValue::Bool(boolean) => (*boolean).into(),
            ModelValue::Text(text) => text.into(),
            ModelValue::List(items) => items.iter().map(JsValue::from).collect::<Array>().into(),
        }
    }
}
