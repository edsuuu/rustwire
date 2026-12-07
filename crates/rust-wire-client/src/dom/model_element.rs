use super::JavascriptValue;
use crate::models::ModelValue;
use js_sys::Array;
use wasm_bindgen::JsValue;
use web_sys::Element;

/// A form element bound to a property with `rw:model`.
pub struct ModelElement;

impl ModelElement {
    pub const SELECTOR: &'static str = "[rw\\:model],[rw\\:model\\.live],[rw\\:model\\.blur]";

    pub fn read_model_path(element: &Element) -> Option<String> {
        ["rw:model", "rw:model.live", "rw:model.blur"].iter().find_map(|name| element.get_attribute(name))
    }

    /// `None` for a radio button that is not checked.
    pub fn read_model_value(element: &Element) -> Option<ModelValue> {
        let read_text =
            || ModelValue::Text(JavascriptValue::read_property(element, "value").as_string().unwrap_or_default());
        let is_checked = || JavascriptValue::read_property(element, "checked").is_truthy();
        match JavascriptValue::read_property(element, "type").as_string().as_deref() {
            Some("checkbox") => Some(ModelValue::Bool(is_checked())),
            Some("radio") => is_checked().then(read_text),
            Some("select-multiple") => {
                let selected = Self::find_select_options(element)
                    .into_iter()
                    .filter(|option| JavascriptValue::read_property(option, "selected").is_truthy());
                Some(ModelValue::List(selected.map(|option| Self::read_option_value(&option)).collect()))
            }
            _ => Some(read_text()),
        }
    }

    pub fn write_model_value(element: &Element, value: &ModelValue) {
        let text = match value {
            ModelValue::Text(text) => text.clone(),
            ModelValue::Bool(boolean) => boolean.to_string(),
            _ => String::new(),
        };
        let read_current = || JavascriptValue::read_property(element, "value").as_string();
        match JavascriptValue::read_property(element, "type").as_string().as_deref() {
            Some("checkbox") => {
                JavascriptValue::write_property(element, "checked", *value == ModelValue::Bool(true));
            }
            Some("radio") => JavascriptValue::write_property(element, "checked", read_current() == Some(text)),
            Some("select-multiple") => {
                for option in Self::find_select_options(element) {
                    let option_value = Self::read_option_value(&option);
                    let is_selected = matches!(value, ModelValue::List(items) if items.contains(&option_value));
                    JavascriptValue::write_property(&option, "selected", is_selected);
                }
            }
            // Rewriting an equal value would move the caret.
            _ if read_current().as_ref() != Some(&text) => JavascriptValue::write_property(element, "value", text),
            _ => {}
        }
    }

    fn find_select_options(select: &Element) -> Vec<JsValue> {
        Array::from(&JavascriptValue::read_property(select, "options")).iter().collect()
    }

    fn read_option_value(option: &JsValue) -> String {
        JavascriptValue::convert_to_text(&JavascriptValue::read_property(option, "value"))
    }
}
