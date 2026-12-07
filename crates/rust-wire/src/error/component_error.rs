/// Validation errors: from the field to its messages.
pub type Errors = std::collections::BTreeMap<String, Vec<String>>;

/// The browser asked a component for something it does not have or accept.
#[derive(Debug)]
pub enum ComponentError {
    /// The route cannot render a component with this name.
    UnknownComponent {
        /// Component name.
        component: String,
    },
    /// The component has no such action.
    UnknownAction {
        /// Method name.
        action: String,
    },
    /// The component does not listen to this event.
    UnknownListener {
        /// Event name.
        event: String,
    },
    /// The component has no such property.
    UnknownProperty {
        /// The field.
        property: String,
    },
    /// The value does not fit the property.
    InvalidPropertyValue {
        /// The property path.
        property: String,
    },
    /// The value does not fit the action's parameter.
    InvalidActionArgument {
        /// Parameter name.
        argument: String,
        /// Why it does not fit.
        reason: String,
    },
    /// Returned by an action or hook to stop it: the errors go to the component's error bag and the
    /// request goes on.
    ValidationFailed {
        /// What is invalid.
        errors: Errors,
    },
}

impl ComponentError {
    /// HTTP status.
    pub fn get_status(&self) -> u16 {
        match self {
            Self::UnknownComponent { .. }
            | Self::UnknownAction { .. }
            | Self::UnknownListener { .. }
            | Self::UnknownProperty { .. } => 404,
            Self::InvalidPropertyValue { .. } | Self::InvalidActionArgument { .. } | Self::ValidationFailed { .. } => {
                422
            }
        }
    }

    /// What went wrong.
    pub fn get_message(&self) -> String {
        match self {
            Self::UnknownComponent { .. } => "Unknown component.".to_owned(),
            Self::UnknownAction { action } => format!("No action `{action}`."),
            Self::UnknownListener { .. } => "No listener for this event.".to_owned(),
            Self::UnknownProperty { property } => format!("No property `{property}`."),
            Self::InvalidPropertyValue { property } => format!("Invalid value for the property `{property}`."),
            Self::InvalidActionArgument { argument, reason } => format!("Invalid argument `{argument}`: {reason}"),
            Self::ValidationFailed { .. } => "The given data was invalid.".to_owned(),
        }
    }
}
