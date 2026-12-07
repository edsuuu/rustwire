/// An action written in an attribute: `name` or `name(arguments)`.
#[derive(Debug, PartialEq)]
pub struct ActionCall<'text> {
    pub method_name: &'text str,
    /// The arguments as JSON array text.
    pub arguments_json: String,
}

impl<'text> ActionCall<'text> {
    pub fn parse_attribute_value(value: &'text str) -> Option<Self> {
        let value = value.trim();
        let (method_name, arguments) = match value.split_once('(') {
            Some((method_name, rest)) => (method_name.trim_end(), rest.strip_suffix(')')?),
            None => (value, ""),
        };
        (!method_name.is_empty()).then(|| Self { method_name, arguments_json: format!("[{arguments}]") })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_calls() {
        let parse = ActionCall::parse_attribute_value;
        let call = |method_name, arguments: &str| Some(ActionCall { method_name, arguments_json: arguments.into() });
        assert_eq!(parse(" save "), call("save", "[]"));
        assert_eq!(parse("add(10, \"a)\")"), call("add", "[10, \"a)\"]"));
        assert_eq!(parse("go()"), call("go", "[]"));
        assert_eq!(parse("add(1"), None);
        assert_eq!(parse(""), None);
    }
}
