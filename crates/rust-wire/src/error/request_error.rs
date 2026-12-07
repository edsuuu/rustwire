/// The browser sent something that cannot be read or is too big.
#[derive(Debug)]
pub enum RequestError {
    /// The body is not an update request.
    MalformedPayload,
    /// The body is above [`RequestLimits::MAXIMUM_BODY_BYTES`](crate::RequestLimits::MAXIMUM_BODY_BYTES).
    PayloadTooLarge,
    /// Too many components, updates or calls in one request.
    TooManyUpdates,
}

impl RequestError {
    /// HTTP status.
    pub fn get_status(&self) -> u16 {
        match self {
            Self::MalformedPayload => 400,
            Self::PayloadTooLarge | Self::TooManyUpdates => 413,
        }
    }

    /// What went wrong.
    pub fn get_message(&self) -> String {
        match self {
            Self::MalformedPayload => "Malformed update request.",
            Self::PayloadTooLarge => "The request is too large.",
            Self::TooManyUpdates => "Too many updates in one request.",
        }
        .to_owned()
    }
}
