use crate::{Result, SecurityError, WireRequest};

pub(crate) struct CrossSiteGuard;

impl CrossSiteGuard {
    /// A cross-site page can neither send `X-RW` without a preflight nor forge the other two.
    pub(crate) fn check_same_origin(request: &WireRequest) -> Result {
        // ponytail: a proxy must preserve Host, as for any Origin check
        let matches_host = |origin: &String| {
            origin.split_once("://").is_some_and(|(_, host)| host.eq_ignore_ascii_case(&request.host))
        };
        let allowed = request.has_wire_header
            && request.fetch_site.as_deref().is_none_or(|site| site == "same-origin")
            && request.origin.as_ref().is_none_or(matches_host);
        if allowed { Ok(()) } else { Err(SecurityError::CrossSiteRequest.into()) }
    }
}
