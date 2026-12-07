use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::state::PropertyUpdater;
use crate::{ComponentError, Result};

/// The parameters of a call: positional (JSON array) or named (JSON object).
pub struct ActionArguments {
    positional: std::vec::IntoIter<Value>,
    named: Option<Map<String, Value>>,
}

impl ActionArguments {
    /// Wraps the JSON arguments of a call.
    pub fn new(arguments: Value) -> Self {
        let (positional, named) = match arguments {
            Value::Object(named) => (Vec::new(), Some(named)),
            Value::Array(positional) => (positional, None),
            Value::Null => (Vec::new(), None),
            other => (vec![other], None),
        };
        Self { positional: positional.into_iter(), named }
    }

    /// The next positional parameter, or the one called `name`. A missing parameter is `null`.
    ///
    /// # Errors
    ///
    /// [`ComponentError::InvalidActionArgument`] when the value does not fit `ValueType`.
    pub fn take_argument<ValueType: DeserializeOwned>(&mut self, name: &str) -> Result<ValueType> {
        let value = match &mut self.named {
            Some(named) => named.remove(name),
            None => self.positional.next(),
        };
        PropertyUpdater::deserialize_leniently(value.unwrap_or(Value::Null)).map_err(|error| {
            ComponentError::InvalidActionArgument { argument: name.to_owned(), reason: error.to_string() }.into()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn arguments_are_taken_in_order_or_by_name_and_coerced() {
        let mut arguments = ActionArguments::new(json!(["5", ""]));
        assert_eq!(arguments.take_argument::<i64>("first").unwrap(), 5);
        assert_eq!(arguments.take_argument::<Option<i64>>("second").unwrap(), None);
        assert_eq!(arguments.take_argument::<String>("third").unwrap_err().get_status(), 422);
        assert!(ActionArguments::new(json!({ "on": "true" })).take_argument::<bool>("on").unwrap());
    }
}
