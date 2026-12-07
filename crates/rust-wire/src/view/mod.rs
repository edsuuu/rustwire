//! Rendering: what views write into, and what the macros' output calls.

mod html_document;
mod html_escaper;
mod view_renderer;

pub(crate) use html_document::HtmlDocument;
pub use html_escaper::HtmlEscaper;
pub(crate) use view_renderer::Children;
pub use view_renderer::ViewRenderer;
