use std::fmt::{Display, Write};

use serde::Serialize;

/// Makes values safe to put in HTML.
pub struct HtmlEscaper;

impl HtmlEscaper {
    /// Escapes `& < > " '` for HTML.
    pub fn escape_text(text: &str) -> String {
        let mut output = String::with_capacity(text.len());
        for character in text.chars() {
            match character {
                '&' => output.push_str("&amp;"),
                '<' => output.push_str("&lt;"),
                '>' => output.push_str("&gt;"),
                '"' => output.push_str("&quot;"),
                '\'' => output.push_str("&#039;"),
                other => output.push(other),
            }
        }
        output
    }

    /// JSON text, for action arguments:
    /// `rw:click="pick({{ rust_wire::HtmlEscaper::encode_json(&id) }})"`.
    /// A value that cannot be serialized becomes `null`.
    pub fn encode_json(value: &impl Serialize) -> String {
        serde_json::to_string(value).unwrap_or_else(|_| "null".to_owned())
    }

    /// `{{ value }}` in a template.
    #[doc(hidden)]
    pub fn write_escaped(output: &mut String, value: &dyn Display) {
        output.push_str(&Self::escape_text(&value.to_string()));
    }

    /// `{!! value !!}` in a template.
    #[doc(hidden)]
    pub fn write_unescaped(output: &mut String, value: &dyn Display) {
        let _ = write!(output, "{value}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaping() {
        let mut output = String::new();
        HtmlEscaper::write_escaped(&mut output, &"<a b='1'>&\"");
        HtmlEscaper::write_unescaped(&mut output, &"<br>");
        assert_eq!(output, "&lt;a b=&#039;1&#039;&gt;&amp;&quot;<br>");
        assert_eq!(HtmlEscaper::encode_json(&"a"), "\"a\"");
    }
}
