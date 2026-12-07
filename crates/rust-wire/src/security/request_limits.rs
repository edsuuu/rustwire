use crate::{RequestError, Result};

/// How much one request may ask for.
pub struct RequestLimits;

impl RequestLimits {
    /// Above this an update is answered with 413; adapters also limit what they read.
    pub const MAXIMUM_BODY_BYTES: usize = 256 * 1024;
    pub(crate) const MAXIMUM_NESTING: u8 = 8;
    // Without these `a.999999999` allocates gigabytes and a very long path overflows the stack.
    pub(crate) const MAXIMUM_PATH_DEPTH: usize = 64;
    pub(crate) const MAXIMUM_LIST_GAP: usize = 100;
    // Each component, update and call costs a pass over a state.
    const MAXIMUM_COMPONENTS: usize = 50;
    const MAXIMUM_UPDATES: usize = 200;
    const MAXIMUM_CALLS: usize = 50;

    pub(crate) fn check_body_size(body: &[u8]) -> Result {
        if body.len() > Self::MAXIMUM_BODY_BYTES {
            return Err(RequestError::PayloadTooLarge.into());
        }
        Ok(())
    }

    /// `sizes` has the `(updates, calls)` of each component.
    pub(crate) fn check_update_counts(components: usize, mut sizes: impl Iterator<Item = (usize, usize)>) -> Result {
        let too_many = |(updates, calls)| updates > Self::MAXIMUM_UPDATES || calls > Self::MAXIMUM_CALLS;
        if components > Self::MAXIMUM_COMPONENTS || sizes.any(too_many) {
            return Err(RequestError::TooManyUpdates.into());
        }
        Ok(())
    }
}
