use std::fmt::Display;

use crate::{ApplicationError, ComponentError, ConfigurationError, RequestError, SecurityError};

/// The result of actions, hooks and rendering.
pub type Result<Value = ()> = std::result::Result<Value, WireError>;

/// A request that failed. On purpose it implements neither `Display` nor `std::error::Error`, so
/// that any error can be converted into it with `?`.
#[derive(Debug)]
pub enum WireError {
    /// The browser sent something that cannot be read or is too big.
    Request(RequestError),
    /// The browser sent something it is not allowed to.
    Security(SecurityError),
    /// The browser asked a component for something it does not have or accept.
    Component(ComponentError),
    /// The application is set up wrong.
    Configuration(ConfigurationError),
    /// The application's own code failed.
    Application(ApplicationError),
}

impl WireError {
    /// HTTP status.
    pub fn get_status(&self) -> u16 {
        match self {
            Self::Request(error) => error.get_status(),
            Self::Security(error) => error.get_status(),
            Self::Component(error) => error.get_status(),
            Self::Configuration(_) | Self::Application(_) => 500,
        }
    }

    /// What went wrong, for logs. Use [`Self::get_public_message`] for the browser.
    pub fn get_message(&self) -> String {
        match self {
            Self::Request(error) => error.get_message(),
            Self::Security(error) => error.get_message(),
            Self::Component(error) => error.get_message(),
            Self::Configuration(error) => error.get_message(),
            Self::Application(error) => error.get_message().to_owned(),
        }
    }

    /// The message the browser may see: `None` for configuration and application errors.
    pub fn get_public_message(&self) -> Option<String> {
        match self {
            Self::Configuration(_) | Self::Application(_) => None,
            _ => Some(self.get_message()),
        }
    }
}

impl<Source: Display + Send + Sync + 'static> From<Source> for WireError {
    fn from(source: Source) -> Self {
        Self::Application(ApplicationError::new(source))
    }
}

impl From<RequestError> for WireError {
    fn from(error: RequestError) -> Self {
        Self::Request(error)
    }
}

impl From<SecurityError> for WireError {
    fn from(error: SecurityError) -> Self {
        Self::Security(error)
    }
}

impl From<ComponentError> for WireError {
    fn from(error: ComponentError) -> Self {
        Self::Component(error)
    }
}

impl From<ConfigurationError> for WireError {
    fn from(error: ConfigurationError) -> Self {
        Self::Configuration(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Errors;

    #[test]
    fn every_variant_has_its_status_and_hides_server_messages() {
        let name = || "secret".to_owned();
        let errors: Vec<(WireError, u16)> = vec![
            (RequestError::MalformedPayload.into(), 400),
            (RequestError::PayloadTooLarge.into(), 413),
            (RequestError::TooManyUpdates.into(), 413),
            (SecurityError::CrossSiteRequest.into(), 403),
            (SecurityError::LockedProperty { property: name() }.into(), 403),
            (SecurityError::TamperedSnapshot.into(), 419),
            (SecurityError::SnapshotFromAnotherPage.into(), 419),
            (SecurityError::OutdatedSnapshot.into(), 419),
            (SecurityError::Forbidden { reason: name() }.into(), 403),
            (ComponentError::UnknownComponent { component: name() }.into(), 404),
            (ComponentError::UnknownAction { action: name() }.into(), 404),
            (ComponentError::UnknownListener { event: name() }.into(), 404),
            (ComponentError::UnknownProperty { property: name() }.into(), 404),
            (ComponentError::InvalidPropertyValue { property: name() }.into(), 422),
            (ComponentError::InvalidActionArgument { argument: name(), reason: name() }.into(), 422),
            (ComponentError::ValidationFailed { errors: Errors::new() }.into(), 422),
            (ConfigurationError::MissingSigningKey.into(), 500),
            (ConfigurationError::DuplicateChildKey { key: name() }.into(), 500),
            (ConfigurationError::NestingTooDeep.into(), 500),
            (ConfigurationError::UnnamedChildParameter.into(), 500),
            (ConfigurationError::StateIsNotAnObject { component: "secret" }.into(), 500),
            (ConfigurationError::MissingRootElement { component: "secret" }.into(), 500),
            (WireError::from("secret"), 500),
        ];
        for (error, status) in errors {
            assert_eq!(error.get_status(), status, "{error:?}");
            assert!(!error.get_message().is_empty(), "{error:?}");
            assert_eq!(error.get_public_message().is_none(), status == 500, "{error:?}");
        }
    }
}
