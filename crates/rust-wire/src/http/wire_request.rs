use std::any::Any;
use std::sync::Arc;

/// What the engine needs from an HTTP request. Built by an adapter.
pub struct WireRequest {
    /// Value of the `Host` header.
    pub host: String,
    /// Path, as requested.
    pub path: String,
    /// Undecoded query, `""` when there is none.
    pub query: String,
    /// `Origin` header.
    pub origin: Option<String>,
    /// `Sec-Fetch-Site` header.
    pub fetch_site: Option<String>,
    /// Whether the `X-RW` header is present.
    pub has_wire_header: bool,
    /// CSRF token handed to the browser, `""` = none.
    pub csrf_token: String,
    /// Base URL of the client files, without a trailing slash, such as `/_rw/<version>`.
    pub assets_url: String,
    /// HMAC key, at least 32 bytes.
    pub signing_key: Vec<u8>,
    /// What `context.get_host_request::<RequestType>()` returns.
    pub host_request: Arc<dyn Any + Send + Sync>,
}

impl WireRequest {
    /// The page's path and query, which its snapshots are bound to and its updates are posted to.
    /// Exactly one leading `/`: `//host` or `/\host` would send updates, and the token, elsewhere.
    pub(crate) fn build_page_url(&self) -> String {
        let path = format!("/{}", self.path.trim_start_matches(['/', '\\']));
        if self.query.is_empty() { path } else { format!("{path}?{}", self.query) }
    }
}
