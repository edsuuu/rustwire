//! The framework-neutral request and response.

mod wire_request;
mod wire_response;

pub use wire_request::WireRequest;
pub use wire_response::WireResponse;
