use serde_json::{Map, Value};

use crate::state::PropertyUpdater;
use crate::{Component, Result};

/// The `#[url]` fields of a component and the page's query string.
pub(crate) struct QueryString;

impl QueryString {
    pub(crate) fn fill_url_properties<ComponentType: Component>(
        mut component: ComponentType,
        query: &str,
    ) -> Result<ComponentType> {
        let mut state = Value::Object(PropertyUpdater::read_state(&component)?);
        for (field, key) in ComponentType::URL {
            let found = form_urlencoded::parse(query.as_bytes()).find(|(name, _)| name == key);
            let Some((_, value)) = found else { continue };
            // A hand-edited URL is no reason to fail the page: a value that does not fit is ignored.
            let mut next = state.clone();
            if let Ok(filled) = PropertyUpdater::assign_property(&mut next, field, Value::String(value.into_owned())) {
                (component, state) = (filled, next);
            }
        }
        Ok(component)
    }

    /// `#[url]` fields as query values; `null` removes the key because the field is at its default.
    pub(crate) fn build_url_values<ComponentType: Component>(
        component: &ComponentType,
    ) -> Result<Option<Map<String, Value>>> {
        if ComponentType::URL.is_empty() {
            return Ok(None);
        }
        let state = PropertyUpdater::read_state(component)?;
        let default = PropertyUpdater::read_state(&ComponentType::default())?;
        let query = ComponentType::URL
            .iter()
            .map(|(field, key)| {
                let value = match state.get(*field) {
                    value if value == default.get(*field) => Value::Null,
                    Some(Value::String(text)) => Value::String(text.clone()),
                    Some(Value::Null) | None => Value::Null,
                    // ponytail: lists and structs go out as JSON text and are not read back
                    Some(value) => Value::String(value.to_string()),
                };
                ((*key).to_owned(), value)
            })
            .collect();
        Ok(Some(query))
    }
}
