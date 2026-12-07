use axum::extract::Request;
use axum::http::{StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Redirect, Response};

// Demo only: anyone can forge this cookie. A real app checks a signed session here.
const COOKIE: &str = "demo_admin=1";

pub struct DemoLogin;

impl DemoLogin {
    pub async fn require_login(request: Request, next: Next) -> Response {
        let cookies = request.headers().get(header::COOKIE).and_then(|value| value.to_str().ok());
        if cookies.is_some_and(|cookies| cookies.split(';').any(|cookie| cookie.trim() == COOKIE)) {
            next.run(request).await
        } else {
            (StatusCode::UNAUTHORIZED, "Visit /login first.").into_response()
        }
    }

    pub async fn log_in() -> impl IntoResponse {
        ([(header::SET_COOKIE, format!("{COOKIE}; Path=/; HttpOnly; SameSite=Lax"))], Redirect::to("/admin"))
    }
}
