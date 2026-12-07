//! Rendering: what views write into, and what the macros' output calls.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;

use crate::{BoxFuture, Component, Errors, Req, Result, engine};

/// `tag name, component id` of each nested component, by key.
pub(crate) type Children = BTreeMap<String, (String, String)>;

/// O estado da renderização de um componente.
pub struct Render {
    pub(crate) req: Arc<Req>,
    pub(crate) errors: Errors,
    /// Children of the previous render: these are emitted as stubs.
    pub(crate) previous: Children,
    /// Children of this render, signed into the next snapshot.
    pub(crate) children: Children,
    /// How deep this component is nested; the page's root is 0.
    pub(crate) depth: u8,
}

impl Render {
    pub(crate) fn new(req: Arc<Req>, errors: Errors, previous: Children, depth: u8) -> Self {
        Self { req, errors, previous, children: Children::new(), depth }
    }

    /// A primeira mensagem de erro de `field`.
    pub fn error(&self, field: &str) -> Option<&str> {
        self.errors.get(field)?.first().map(String::as_str)
    }

    /// Renderiza o componente filho `C` sob a chave `key`.
    pub fn child<'a, C: Component>(
        &'a mut self,
        out: &'a mut String,
        key: String,
        params: Value,
    ) -> BoxFuture<'a, Result> {
        engine::child::<C>(self, out, key, params)
    }
}

/// Escapa `& < > " '` para HTML.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#039;"),
            c => out.push(c),
        }
    }
    out
}

/// Texto JSON, para argumentos de actions: `rw:click="pick({{ rust_wire::json(&id) }})"`.
/// Um valor que não pode ser serializado vira `null`.
pub fn json(value: &impl Serialize) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".to_owned())
}

pub(crate) fn bare_document(title: &str, body: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title></head><body>{body}</body></html>",
        escape(title)
    )
}

#[doc(hidden)]
pub mod __private {
    use std::fmt::{Display, Write};

    pub use serde_json;

    pub fn text(out: &mut String, value: &dyn Display) {
        out.push_str(&super::escape(&value.to_string()));
    }

    pub fn raw(out: &mut String, value: &dyn Display) {
        let _ = write!(out, "{value}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaping() {
        let mut out = String::new();
        __private::text(&mut out, &"<a b='1'>&\"");
        __private::raw(&mut out, &"<br>");
        assert_eq!(out, "&lt;a b=&#039;1&#039;&gt;&amp;&quot;<br>");
        assert_eq!(json(&"a"), "\"a\"");
    }
}
