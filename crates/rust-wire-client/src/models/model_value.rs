/// A model element's value, or the state value it is bound to.
#[derive(Debug, PartialEq)]
pub enum ModelValue {
    Null,
    Bool(bool),
    Text(String),
    List(Vec<String>),
}

impl ModelValue {
    /// Whether the element's value has to be sent (or rewritten) given the state.
    pub fn differs_from_state(&self, state: &Self) -> bool {
        match (self, state) {
            (Self::Text(text), Self::Null) => !text.is_empty(),
            (Self::Bool(boolean), Self::Null) => *boolean,
            (Self::List(items), Self::Null) => !items.is_empty(),
            (Self::Text(text), Self::Bool(boolean)) => *text != boolean.to_string(),
            _ => self != state,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_model_differences() {
        let text = |value: &str| ModelValue::Text(value.into());
        let differs = |model: ModelValue, state: ModelValue| model.differs_from_state(&state);
        assert!(!differs(text("5"), text("5")));
        assert!(differs(text("6"), text("5")));
        assert!(!differs(text(""), ModelValue::Null));
        assert!(differs(text("x"), ModelValue::Null));
        assert!(!differs(ModelValue::Bool(false), ModelValue::Null));
        assert!(differs(ModelValue::Bool(false), ModelValue::Bool(true)));
        assert!(!differs(text("true"), ModelValue::Bool(true)));
        assert!(!differs(ModelValue::List(vec![]), ModelValue::Null));
        assert!(differs(ModelValue::List(vec!["1".into()]), ModelValue::List(vec![])));
    }
}
