use std::any::Any;
use std::fmt::Display;

/// Anything the application's own code returned with `?`. Its message never reaches the browser.
#[derive(Debug)]
pub struct ApplicationError {
    message: String,
    source: Box<dyn Any + Send + Sync>,
}

impl ApplicationError {
    pub(crate) fn new(source: impl Display + Send + Sync + 'static) -> Self {
        Self { message: source.to_string(), source: Box::new(source) }
    }

    /// The original error's text.
    pub fn get_message(&self) -> &str {
        &self.message
    }

    /// The original error, so that an adapter can hand it back to its framework.
    pub fn into_source(self) -> Box<dyn Any + Send + Sync> {
        self.source
    }
}
