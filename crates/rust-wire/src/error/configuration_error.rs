/// The application is set up wrong. Its message never reaches the browser.
#[derive(Debug)]
pub enum ConfigurationError {
    /// The adapter has no signing key.
    MissingSigningKey,
    /// Two nested components share a key.
    DuplicateChildKey {
        /// The key.
        key: String,
    },
    /// Components are nested deeper than allowed.
    NestingTooDeep,
    /// The parameters of a nested component are not named.
    UnnamedChildParameter,
    /// A component serializes to something other than a JSON object.
    StateIsNotAnObject {
        /// Component name.
        component: &'static str,
    },
    /// A view has no element to carry the component's attributes.
    MissingRootElement {
        /// Component name.
        component: &'static str,
    },
}

impl ConfigurationError {
    /// What went wrong.
    pub fn get_message(&self) -> String {
        match self {
            Self::MissingSigningKey => "No signing key: initialize the adapter before serving.".to_owned(),
            Self::DuplicateChildKey { key } => format!("Two nested components have the key `{key}`."),
            Self::NestingTooDeep => "Components are nested too deeply.".to_owned(),
            Self::UnnamedChildParameter => "The parameters of a nested component must be named.".to_owned(),
            Self::StateIsNotAnObject { component } => {
                format!("The component `{component}` must serialize to a JSON object.")
            }
            Self::MissingRootElement { component } => format!("The view of `{component}` has no root element."),
        }
    }
}
