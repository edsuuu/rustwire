//! One error type, split by who caused the failure.

mod application_error;
mod component_error;
mod configuration_error;
mod request_error;
mod security_error;
mod wire_error;

pub use application_error::ApplicationError;
pub use component_error::{ComponentError, Errors};
pub use configuration_error::ConfigurationError;
pub use request_error::RequestError;
pub use security_error::SecurityError;
pub use wire_error::{Result, WireError};
