/// The query string of the page address.
pub struct QueryString;

impl QueryString {
    /// Applies `changes` (already percent-encoded; `None` removes the key) to `location.search`,
    /// leaving other parameters byte for byte. Returns `""` or `?...`.
    // ponytail: keys are compared as encoded text, decode both sides if aliases ever need escaping
    pub fn merge_changes(search: &str, changes: &[(String, Option<String>)]) -> String {
        let mut pairs: Vec<String> =
            search.trim_start_matches('?').split('&').filter(|pair| !pair.is_empty()).map(String::from).collect();
        for (key, value) in changes {
            let is_key = |pair: &String| pair.split('=').next() == Some(key);
            let position = pairs.iter().position(is_key).unwrap_or(pairs.len());
            pairs.retain(|pair| !is_key(pair));
            if let Some(value) = value {
                pairs.insert(position.min(pairs.len()), format!("{key}={value}"));
            }
        }
        if pairs.is_empty() { String::new() } else { format!("?{}", pairs.join("&")) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_query_changes() {
        let change = |key: &str, value: Option<&str>| (key.to_string(), value.map(String::from));
        let merge = QueryString::merge_changes;
        assert_eq!(merge("", &[change("count", Some("3"))]), "?count=3");
        assert_eq!(merge("?a=%20&count=1&b", &[change("count", Some("2"))]), "?a=%20&count=2&b");
        assert_eq!(merge("?count=1&count=9", &[change("count", None)]), "");
    }
}
