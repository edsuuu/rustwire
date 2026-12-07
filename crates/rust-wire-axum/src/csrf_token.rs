/// The application's own CSRF token, inserted as a request extension. The client sends it back in
/// `X-CSRF-TOKEN`.
#[derive(Debug, Clone)]
pub struct CsrfToken(pub String);
