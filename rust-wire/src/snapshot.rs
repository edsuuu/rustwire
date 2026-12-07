//! Signed snapshots, property paths, and the HTML root element.

use serde_json::Value;

/// `"<hex hmac-sha256>.<json>"`.
pub(crate) fn sign(key: &[u8], json: &str) -> String {
    todo!()
}

/// The JSON of a snapshot whose MAC matches (compared in constant time).
pub(crate) fn verify<'a>(key: &[u8], snapshot: &'a str) -> Option<&'a str> {
    todo!()
}

/// Sets the value at a dotted path. `false` when the path can't be applied.
pub(crate) fn data_set(target: &mut Value, path: &str, value: Value) -> bool {
    todo!()
}

/// Inserts `attributes` right after the first element's tag name. Returns the HTML and the tag name.
pub(crate) fn insert_attributes(html: &str, attributes: &str) -> Option<(String, String)> {
    todo!()
}
