use crate::{Component, ConfigurationError, HtmlEscaper, Result, WireRequest};

/// What the engine writes into the HTML a view produced.
pub(crate) struct HtmlDocument;

impl HtmlDocument {
    pub(crate) fn create_bare_document(title: &str, body: &str) -> String {
        format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title></head><body>{body}</body></html>",
            HtmlEscaper::escape_text(title)
        )
    }

    pub(crate) fn build_root_attributes<ComponentType: Component>(id: &str) -> String {
        let mut attributes = format!(
            "rw:id=\"{}\" rw:name=\"{}\"",
            HtmlEscaper::escape_text(id),
            HtmlEscaper::escape_text(ComponentType::NAME)
        );
        if !ComponentType::LISTENERS.is_empty() {
            let events: Vec<_> = ComponentType::LISTENERS.iter().map(|(event, _)| *event).collect();
            attributes.push_str(&format!(" rw:on=\"{}\"", HtmlEscaper::escape_text(&events.join(","))));
        }
        attributes
    }

    /// Puts `attributes` on the view's root element. Returns the HTML and the tag name.
    pub(crate) fn add_root_attributes<ComponentType: Component>(
        html: &str,
        attributes: &str,
    ) -> Result<(String, String)> {
        Self::insert_attributes(html, attributes)
            .ok_or_else(|| ConfigurationError::MissingRootElement { component: ComponentType::NAME }.into())
    }

    pub(crate) fn inject_client_assets(mut html: String, request: &WireRequest) -> String {
        let assets = HtmlEscaper::escape_text(&request.assets_url);
        let style = format!("<link rel=\"stylesheet\" href=\"{assets}/rw.css\">");
        let script = format!(
            "<script type=\"module\" src=\"{assets}/rw.js\" data-rw-url=\"{}\" data-rw-csrf=\"{}\"></script>",
            HtmlEscaper::escape_text(&request.build_page_url()),
            HtmlEscaper::escape_text(&request.csrf_token),
        );
        let head = html.find("</head>").unwrap_or(0);
        html.insert_str(head, &style);
        let body = html.rfind("</body>").unwrap_or(html.len());
        html.insert_str(body, &script);
        html
    }

    /// Inserts `attributes` right after the first element's tag name.
    fn insert_attributes(html: &str, attributes: &str) -> Option<(String, String)> {
        let mut from = 0;
        loop {
            let open = from + html[from..].find('<')?;
            let rest = &html[open + 1..];
            if rest.starts_with("!--") {
                from = open + html[open..].find("-->")?;
            } else if rest.starts_with(|first: char| first.is_ascii_alphabetic()) {
                let is_end = |character: char| !character.is_ascii_alphanumeric() && character != '-';
                let length = rest.find(is_end).unwrap_or(rest.len());
                let end = open + 1 + length;
                let with = format!("{} {attributes}{}", &html[..end], &html[end..]);
                return Some((with, rest[..length].to_owned()));
            } else {
                from = open + 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attributes_go_on_the_first_element() {
        let source = "  <!-- <p> --> <my-el class=\"a\">x</my-el>";
        let (html, tag) = HtmlDocument::insert_attributes(source, "id=\"1\"").unwrap();
        assert_eq!(html, "  <!-- <p> --> <my-el id=\"1\" class=\"a\">x</my-el>");
        assert_eq!(tag, "my-el");
        assert!(HtmlDocument::insert_attributes("just text <!-- <b> -->", "x").is_none());
    }
}
