use super::{ElementFinder, JavascriptValue, ModelElement};
use crate::models::ModelValue;
use js_sys::{Array, JSON};
use wasm_bindgen::JsValue;
use web_sys::Element;

/// The snapshot and state kept on a component's root element.
pub struct ComponentRoot;

impl ComponentRoot {
    /// Moves new snapshots from the attribute to the `__rw` property and fills their models.
    pub fn adopt_new_snapshots() {
        for root in ElementFinder::find_elements_in_page("[rw\\:snapshot]") {
            let snapshot = root.get_attribute("rw:snapshot").unwrap_or_default();
            Self::write_snapshot(&root, snapshot.into());
            let _ = root.remove_attribute("rw:snapshot");
            Self::fill_model_elements(&root, &[]);
        }
    }

    pub fn read_snapshot(root: &Element) -> Option<String> {
        JavascriptValue::read_property(root, "__rw").as_string()
    }

    pub fn write_snapshot(root: &Element, snapshot: JsValue) {
        JavascriptValue::write_property(root, "__rw", snapshot);
    }

    pub fn read_state(root: &Element) -> JsValue {
        let snapshot = Self::read_snapshot(root).unwrap_or_default();
        let json = snapshot.split_once('.').and_then(|(_, json)| JSON::parse(json).ok());
        json.map_or(JsValue::UNDEFINED, |json| JavascriptValue::read_property(&json, "state"))
    }

    /// The value at a dotted `path` inside the state.
    pub fn read_state_value(state: &JsValue, path: &str) -> ModelValue {
        let value = path.split('.').fold(state.clone(), |value, key| JavascriptValue::read_property(&value, key));
        if let Some(boolean) = value.as_bool() {
            ModelValue::Bool(boolean)
        } else if Array::is_array(&value) {
            ModelValue::List(Array::from(&value).iter().map(|item| JavascriptValue::convert_to_text(&item)).collect())
        } else if value.is_string() || value.as_f64().is_some() {
            ModelValue::Text(JavascriptValue::convert_to_text(&value))
        } else {
            ModelValue::Null
        }
    }

    /// Fills the models from the state, except the `edited` ones.
    pub fn fill_model_elements(root: &Element, edited: &[Element]) {
        let state = Self::read_state(root);
        for element in ElementFinder::find_owned_elements(root, ModelElement::SELECTOR) {
            if let Some(path) = ModelElement::read_model_path(&element).filter(|_| !edited.contains(&element)) {
                ModelElement::write_model_value(&element, &Self::read_state_value(&state, &path));
            }
        }
    }
}
