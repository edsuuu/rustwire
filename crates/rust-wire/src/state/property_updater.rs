use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::{Component, ComponentError, ConfigurationError, RequestLimits, Result, SecurityError};

/// Writes values that came from the browser into a component's state.
pub(crate) struct PropertyUpdater;

impl PropertyUpdater {
    pub(crate) fn read_state<ComponentType: Component>(component: &ComponentType) -> Result<Map<String, Value>> {
        match serde_json::to_value(component) {
            Ok(Value::Object(state)) => Ok(state),
            _ => Err(ConfigurationError::StateIsNotAnObject { component: ComponentType::NAME }.into()),
        }
    }

    /// An update asked by the browser: the property must exist and not be locked.
    pub(crate) fn update_property<ComponentType: Component>(
        state: &mut Value,
        path: &str,
        value: Value,
    ) -> Result<ComponentType> {
        let field = path.split('.').next().unwrap_or(path);
        if ComponentType::LOCKED.contains(&field) {
            return Err(SecurityError::LockedProperty { property: field.to_owned() }.into());
        }
        if state.get(field).is_none() {
            return Err(ComponentError::UnknownProperty { property: field.to_owned() }.into());
        }
        Self::assign_property(state, path, value)
    }

    /// Sets one property path, coercing a string from the browser when the typed field needs it.
    pub(crate) fn assign_property<ComponentType: Component>(
        state: &mut Value,
        path: &str,
        value: Value,
    ) -> Result<ComponentType> {
        let coerced = Self::coerce_text(&value);
        for value in std::iter::once(value).chain(coerced) {
            if !Self::set_path_value(state, path, value) {
                break;
            }
            if let Ok(component) = ComponentType::deserialize(&*state) {
                return Ok(component);
            }
        }
        Err(ComponentError::InvalidPropertyValue { property: path.to_owned() }.into())
    }

    /// Deserializes `value`; when that fails and `value` is a string, retries with the coerced value.
    /// Browsers send every input as a string, so `"5"` must fit an `i64` and `""` an `Option<i64>`.
    pub(crate) fn deserialize_leniently<ValueType: DeserializeOwned>(
        value: Value,
    ) -> std::result::Result<ValueType, serde_json::Error> {
        match serde_json::from_value(value.clone()) {
            Ok(parsed) => Ok(parsed),
            Err(error) => match Self::coerce_text(&value) {
                Some(coerced) => serde_json::from_value(coerced).map_err(|_| error),
                None => Err(error),
            },
        }
    }

    /// What a string could have meant: `""` is null, `"5"` and `"1.5"` are numbers, `"true"`/`"false"` booleans.
    fn coerce_text(value: &Value) -> Option<Value> {
        let text = value.as_str()?;
        if text.is_empty() {
            return Some(Value::Null);
        }
        if let Ok(integer) = text.parse::<i64>() {
            return Some(json!(integer));
        }
        if let Ok(float) = text.parse::<f64>() {
            return serde_json::Number::from_f64(float).map(Value::Number);
        }
        text.parse::<bool>().ok().map(Value::Bool)
    }

    /// Sets the value at a dotted path. `false` when the path can't be applied.
    fn set_path_value(target: &mut Value, path: &str, value: Value) -> bool {
        if path.split('.').count() > RequestLimits::MAXIMUM_PATH_DEPTH {
            return false;
        }
        let mut target = target;
        for segment in path.split('.') {
            match Self::find_or_create_slot(target, segment) {
                Some(next) => target = next,
                None => return false,
            }
        }
        *target = value;
        true
    }

    /// The place for `segment` inside `target`, creating it (as `null`) when missing.
    fn find_or_create_slot<'state>(target: &'state mut Value, segment: &str) -> Option<&'state mut Value> {
        if !target.is_array() && !target.is_object() {
            *target = Value::Object(Map::new());
        }
        match target {
            Value::Object(map) => Some(map.entry(segment).or_insert(Value::Null)),
            Value::Array(items) => {
                let index = segment.parse::<usize>().ok()?;
                if index >= items.len() {
                    if index - items.len() > RequestLimits::MAXIMUM_LIST_GAP {
                        return None;
                    }
                    items.resize(index + 1, Value::Null);
                }
                items.get_mut(index)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_a_path_sets_pushes_and_is_bounded() {
        let set = PropertyUpdater::set_path_value;
        let mut state = json!({ "form": { "a": 1 }, "list": [1], "none": null });
        assert!(set(&mut state, "form.c.d", json!("x")));
        assert!(set(&mut state, "list.2", json!(3)));
        assert!(set(&mut state, "none.k", json!(1)));
        assert_eq!(state, json!({ "form": { "a": 1, "c": { "d": "x" } }, "list": [1, null, 3], "none": { "k": 1 } }));
        assert!(!set(&mut state, "list.999999999", json!(1)));
        assert!(!set(&mut state, "list.x", json!(1)));
        assert!(!set(&mut state, &"a.".repeat(100), json!(1)));
    }
}
