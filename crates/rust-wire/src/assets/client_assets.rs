/// The embedded files of the browser client.
pub struct ClientAssets;

impl ClientAssets {
    /// The crate version, which is part of the URLs of the client files.
    pub const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    /// One of the embedded files: `(content type, bytes)`.
    pub fn find_file(file: &str) -> Option<(&'static str, &'static [u8])> {
        const JAVASCRIPT: &str = "text/javascript; charset=utf-8";
        Some(match file {
            "rw.js" => (JAVASCRIPT, include_bytes!("../../assets/rw.js")),
            "rw.css" => ("text/css; charset=utf-8", include_bytes!("../../assets/rw.css")),
            "rust_wire_client.js" => (JAVASCRIPT, include_bytes!("../../assets/rust_wire_client.js")),
            "rust_wire_client_bg.wasm" => ("application/wasm", include_bytes!("../../assets/rust_wire_client_bg.wasm")),
            _ => return None,
        })
    }
}
