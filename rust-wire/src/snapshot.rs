//! Signed snapshots, property paths, and the HTML root element.

use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Map, Value};
use sha2::Sha256;

fn mac(key: &[u8], json: &str) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts a key of any length");
    mac.update(json.as_bytes());
    mac
}

/// `"<hex hmac-sha256>.<json>"`.
pub(crate) fn sign(key: &[u8], json: &str) -> String {
    format!("{}.{json}", hex::encode(mac(key, json).finalize().into_bytes()))
}

/// The JSON of a snapshot whose MAC matches (compared in constant time).
pub(crate) fn verify<'a>(key: &[u8], snapshot: &'a str) -> Option<&'a str> {
    let (tag, json) = snapshot.split_once('.')?;
    mac(key, json).verify_slice(&hex::decode(tag).ok()?).ok()?;
    Some(json)
}

// Updates come from the browser: without limits `a.999999999` allocates gigabytes and a very long path
// overflows the stack.
const MAX_DEPTH: usize = 64;
const MAX_GAP: usize = 100;

/// Sets the value at a dotted path. `false` when the path can't be applied.
pub(crate) fn data_set(target: &mut Value, path: &str, value: Value) -> bool {
    if path.split('.').count() > MAX_DEPTH {
        return false;
    }
    let mut target = target;
    for segment in path.split('.') {
        match slot(target, segment) {
            Some(next) => target = next,
            None => return false,
        }
    }
    *target = value;
    true
}

/// The place for `segment` inside `target`, creating it (as `null`) when missing.
fn slot<'a>(target: &'a mut Value, segment: &str) -> Option<&'a mut Value> {
    if !target.is_array() && !target.is_object() {
        *target = Value::Object(Map::new());
    }
    match target {
        Value::Object(map) => Some(map.entry(segment).or_insert(Value::Null)),
        Value::Array(items) => {
            let index = segment.parse::<usize>().ok()?;
            if index >= items.len() {
                if index - items.len() > MAX_GAP {
                    return None;
                }
                items.resize(index + 1, Value::Null);
            }
            items.get_mut(index)
        }
        _ => None,
    }
}

/// Inserts `attributes` right after the first element's tag name. Returns the HTML and the tag name.
pub(crate) fn insert_attributes(html: &str, attributes: &str) -> Option<(String, String)> {
    let mut from = 0;
    loop {
        let open = from + html[from..].find('<')?;
        let rest = &html[open + 1..];
        if rest.starts_with("!--") {
            from = open + html[open..].find("-->")?;
        } else if rest.starts_with(|first: char| first.is_ascii_alphabetic()) {
            let length = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '-').unwrap_or(rest.len());
            let end = open + 1 + length;
            let with = format!("{} {attributes}{}", &html[..end], &html[end..]);
            return Some((with, rest[..length].to_owned()));
        } else {
            from = open + 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_the_exact_signed_bytes_verify() {
        let signed = sign(&[7; 32], r#"{"a.b":1}"#);
        assert_eq!(verify(&[7; 32], &signed), Some(r#"{"a.b":1}"#));
        assert_eq!(verify(&[8; 32], &signed), None);
        assert_eq!(verify(&[7; 32], &signed.replace('1', "2")), None);
        assert_eq!(verify(&[7; 32], "nodot"), None);
    }

    #[test]
    fn data_set_sets_pushes_and_is_bounded() {
        let mut state = json!({ "form": { "a": 1 }, "list": [1], "none": null });
        assert!(data_set(&mut state, "form.c.d", json!("x")));
        assert!(data_set(&mut state, "list.2", json!(3)));
        assert!(data_set(&mut state, "none.k", json!(1)));
        assert_eq!(state, json!({ "form": { "a": 1, "c": { "d": "x" } }, "list": [1, null, 3], "none": { "k": 1 } }));
        assert!(!data_set(&mut state, "list.999999999", json!(1)));
        assert!(!data_set(&mut state, "list.x", json!(1)));
        assert!(!data_set(&mut state, &"a.".repeat(100), json!(1)));
    }

    #[test]
    fn attributes_go_on_the_first_element() {
        let (html, tag) = insert_attributes("  <!-- <p> --> <my-el class=\"a\">x</my-el>", "id=\"1\"").unwrap();
        assert_eq!(html, "  <!-- <p> --> <my-el id=\"1\" class=\"a\">x</my-el>");
        assert_eq!(tag, "my-el");
        assert!(insert_attributes("just text <!-- <b> -->", "x").is_none());
    }
}
