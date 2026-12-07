/// What the adapter answers with.
#[derive(Debug)]
pub enum WireResponse {
    /// A page.
    Html(String),
    /// The response to an update.
    Json(String),
    /// A redirect from the page's GET.
    Redirect(String),
}
