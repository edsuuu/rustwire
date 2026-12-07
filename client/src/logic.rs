//! Everything that needs no DOM, so it can be tested natively.

/// A model element's value, or the state value it is bound to.
#[derive(Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Text(String),
    List(Vec<String>),
}

/// Whether the element's value has to be sent (or rewritten) given the state.
pub fn differs(model: &Value, state: &Value) -> bool {
    match (model, state) {
        (Value::Text(t), Value::Null) => !t.is_empty(),
        (Value::Bool(b), Value::Null) => *b,
        (Value::List(l), Value::Null) => !l.is_empty(),
        (Value::Text(t), Value::Bool(b)) => *t != b.to_string(),
        _ => model != state,
    }
}

/// `name` or `name(args)` -> the name and the args as JSON array text.
pub fn parse_call(call: &str) -> Option<(&str, String)> {
    let call = call.trim();
    let (name, args) = match call.split_once('(') {
        Some((name, rest)) => (name.trim_end(), rest.strip_suffix(')')?),
        None => (call, ""),
    };
    (!name.is_empty()).then(|| (name, format!("[{args}]")))
}

/// `rw:keydown.enter.prevent` -> `("keydown", ["enter", "prevent"])`.
pub fn split_attribute(name: &str) -> Option<(&str, Vec<&str>)> {
    let mut parts = name.strip_prefix("rw:")?.split('.');
    Some((parts.next()?, parts.collect()))
}

/// True when there is no key modifier, or one of them names the pressed key.
pub fn key_matches(modifiers: &[&str], key: &str) -> bool {
    let mut wanted = modifiers
        .iter()
        .filter_map(|m| match *m {
            "enter" => Some("Enter"),
            "escape" => Some("Escape"),
            "space" => Some(" "),
            "tab" => Some("Tab"),
            _ => None,
        })
        .peekable();
    wanted.peek().is_none() || wanted.any(|w| w == key)
}

/// Applies `changes` (already percent-encoded; `None` removes the key) to `location.search`,
/// leaving other parameters byte for byte. Returns `""` or `?...`.
// ponytail: keys are compared as encoded text, decode both sides if aliases ever need escaping
pub fn merge_query(search: &str, changes: &[(String, Option<String>)]) -> String {
    let mut pairs: Vec<String> =
        search.trim_start_matches('?').split('&').filter(|p| !p.is_empty()).map(String::from).collect();
    for (key, value) in changes {
        let is_key = |p: &String| p.split('=').next() == Some(key);
        let at = pairs.iter().position(is_key).unwrap_or(pairs.len());
        pairs.retain(|p| !is_key(p));
        if let Some(value) = value {
            pairs.insert(at.min(pairs.len()), format!("{key}={value}"));
        }
    }
    if pairs.is_empty() { String::new() } else { format!("?{}", pairs.join("&")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls() {
        assert_eq!(parse_call(" save "), Some(("save", "[]".into())));
        assert_eq!(parse_call("add(10, \"a)\")"), Some(("add", "[10, \"a)\"]".into())));
        assert_eq!(parse_call("go()"), Some(("go", "[]".into())));
        assert_eq!(parse_call("add(1"), None);
        assert_eq!(parse_call(""), None);
    }

    #[test]
    fn attributes_and_keys() {
        assert_eq!(split_attribute("rw:keydown.enter.prevent"), Some(("keydown", vec!["enter", "prevent"])));
        assert_eq!(split_attribute("rw:click"), Some(("click", vec![])));
        assert_eq!(split_attribute("class"), None);
        assert!(key_matches(&[], "a"));
        assert!(key_matches(&["prevent"], "a"));
        assert!(key_matches(&["enter"], "Enter"));
        assert!(key_matches(&["escape", "space"], " "));
        assert!(!key_matches(&["tab"], "a"));
    }

    #[test]
    fn query() {
        let set = |k: &str, v: Option<&str>| (k.to_string(), v.map(String::from));
        assert_eq!(merge_query("", &[set("count", Some("3"))]), "?count=3");
        assert_eq!(merge_query("?a=%20&count=1&b", &[set("count", Some("2"))]), "?a=%20&count=2&b");
        assert_eq!(merge_query("?count=1&count=9", &[set("count", None)]), "");
    }

    #[test]
    fn model_diff() {
        let text = |t: &str| Value::Text(t.into());
        assert!(!differs(&text("5"), &text("5")));
        assert!(differs(&text("6"), &text("5")));
        assert!(!differs(&text(""), &Value::Null));
        assert!(differs(&text("x"), &Value::Null));
        assert!(!differs(&Value::Bool(false), &Value::Null));
        assert!(differs(&Value::Bool(false), &Value::Bool(true)));
        assert!(!differs(&text("true"), &Value::Bool(true)));
        assert!(!differs(&Value::List(vec![]), &Value::Null));
        assert!(differs(&Value::List(vec!["1".into()]), &Value::List(vec![])));
    }
}
