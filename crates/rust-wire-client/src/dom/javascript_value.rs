use js_sys::{JSON, Object, Reflect};
use wasm_bindgen::JsValue;

/// Access to plain JavaScript values and objects.
pub struct JavascriptValue;

impl JavascriptValue {
    pub fn read_property(object: &JsValue, key: &str) -> JsValue {
        Reflect::get(object, &key.into()).unwrap_or(JsValue::UNDEFINED)
    }

    pub fn write_property(object: &JsValue, key: &str, value: impl Into<JsValue>) {
        let _ = Reflect::set(object, &key.into(), &value.into());
    }

    pub fn build_object(entries: &[(&str, JsValue)]) -> JsValue {
        let object = Object::new();
        for (key, value) in entries {
            Self::write_property(&object, key, value.clone());
        }
        object.into()
    }

    // ponytail: integers beyond 2^53 are rounded by JSON.parse, send them as strings if that matters
    pub fn convert_to_text(value: &JsValue) -> String {
        value.as_string().unwrap_or_else(|| JSON::stringify(value).map(String::from).unwrap_or_default())
    }
}
