//! Everything that decides whether the browser may be trusted.

mod cross_site_guard;
mod request_limits;
mod snapshot_signer;

pub(crate) use cross_site_guard::CrossSiteGuard;
pub use request_limits::RequestLimits;
pub(crate) use snapshot_signer::SnapshotSigner;
