//! O adaptador do laravel-rust 0.2.
//!
//! Não há `init`: a chave de assinatura é a `APP_KEY`, e o token de CSRF da sessão é enviado
//! automaticamente (o middleware do framework também roda). Os arquivos do cliente são servidos em
//! `/vendor/rust-wire`, e a aplicação precisa estar na raiz do domínio. Numa action,
//! `cx.host::<laravel::http::Request>()` devolve a requisição, e `?` funciona com `laravel::Result`.
//! Erros que não são de validação voltam ao framework (páginas de erro e status).
//!
//! ```no_run
//! use laravel::validation::Validate;
//! use laravel::{Application, routing::Router};
//! use rust_wire::laravel::{Provider, Routes, page, validate};
//! use rust_wire::{Component, Ctx, Result};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Default, Serialize, Deserialize, Validate, Component)]
//! #[rw(inline = r#"<form rw:submit="send"><input rw:model="email">
//!     @error("email")<p>{{ message }}</p>@enderror<button>Enviar</button></form>"#)]
//! struct Contact {
//!     #[validate(required, email)]
//!     email: String,
//! }
//!
//! #[rust_wire::actions]
//! impl Contact {
//!     pub async fn send(&mut self, cx: &mut Ctx) -> Result {
//!         validate(cx, &*self).await?; // preenche os erros e interrompe a action
//!         self.email.clear();
//!         Ok(())
//!     }
//! }
//!
//! fn web(route: &mut Router) {
//!     route.rw("/contact", page::<Contact>); // GET e POST, com o middleware `web`
//! }
//!
//! fn main() -> std::process::ExitCode {
//!     Application::configure()
//!         .with_providers(|providers| {
//!             providers.add(Provider);
//!         })
//!         .with_routing(|routing, _| {
//!             routing.web(web);
//!         })
//!         .run()
//! }
//! ```

use std::collections::HashMap;
use std::sync::Arc;

use ::laravel::container::Registrar;
use ::laravel::foundation::ServiceProvider;
use ::laravel::http::{IntoResponse, Method, Redirect, Request, Response, header};
use ::laravel::routing::{Handler, Params, Route, Router};
use ::laravel::validation::{Validate, ValidationError};
use serde_json::Value;

use crate::{Component, Ctx, Error, Errors, Reply, Req, Result};

/// Where `Provider` serves the client files.
// ponytail: an app served under a sub-path needs the prefix here
const ASSETS: &str = "/vendor/rust-wire";

/// Serve os arquivos do cliente.
pub struct Provider;

impl ServiceProvider for Provider {
    fn register(&self, app: &mut Registrar) {
        app.routing().assets("rust-wire", ::laravel::embed!("assets"));
    }
}

/// Rotas de componentes: `route.rw(uri, rust_wire::laravel::page::<C>)`.
pub trait Routes {
    /// Registra GET e POST.
    fn rw<H, T>(&mut self, uri: &str, handler: H) -> &mut Route
    where
        H: Handler<T>,
        T: 'static;
}

impl Routes for Router {
    #[track_caller]
    fn rw<H, T>(&mut self, uri: &str, handler: H) -> &mut Route
    where
        H: Handler<T>,
        T: 'static,
    {
        self.on(&[Method::GET, Method::POST], uri, handler)
    }
}

/// O handler da página e das atualizações de um componente.
pub async fn page<C: Component>(
    Params(params): Params<HashMap<String, String>>,
    request: Request,
) -> ::laravel::Result<Response> {
    let post = request.method() == Method::POST;
    // The body is copied out because the request moves into `Req`.
    let body = request.content().cloned().unwrap_or_default();
    let req = req_of(request)?;
    let reply = if post {
        crate::update::<C>(req, &body).await
    } else {
        let params = params.into_iter().map(|(name, value)| (name, Value::String(value))).collect();
        crate::page::<C>(req, params).await
    };
    Ok(match reply.map_err(into_laravel)? {
        Reply::Html(html) => ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response(),
        Reply::Json(json) => ([(header::CONTENT_TYPE, "application/json")], json).into_response(),
        Reply::Redirect(url) => Redirect::to(url).into_response(),
    })
}

fn req_of(request: Request) -> ::laravel::Result<Req> {
    let header = |name: &str| request.header(name).map(str::to_owned);
    // `origin()` honours trusted proxies and keeps the port.
    let origin = request.origin();
    Ok(Req {
        host: origin.split_once("://").map_or(origin.as_str(), |(_, host)| host).to_owned(),
        path: request.path().to_owned(),
        query: request.uri().query().unwrap_or_default().to_owned(),
        origin: header("origin"),
        fetch_site: header("sec-fetch-site"),
        marked: header("x-rw").is_some(),
        // A route outside the `web` group has no session, so no token.
        csrf: ::laravel::session::csrf_token().unwrap_or_default(),
        assets: ASSETS.to_owned(),
        key: request.encrypter()?.key().to_vec(),
        host_request: Arc::new(request),
    })
}

/// The framework's own errors go back untouched.
fn into_laravel(error: Error) -> ::laravel::Error {
    let Error { status, message, source } = error;
    match source.map(|source| source.downcast::<::laravel::Error>()) {
        Some(Ok(original)) => *original,
        // Not `abort_with`: the message of an internal error must not reach the browser.
        _ if status == 500 => ::laravel::Error::msg(message),
        _ => ::laravel::abort_with(status, message),
    }
}

/// Preenche os erros a partir de `#[derive(Validate)]` e interrompe a action se houver algum.
pub async fn validate<T: Validate + Sync>(cx: &mut Ctx, component: &T) -> Result {
    let errors = errors_of(component).await?;
    cx.set_errors(errors.clone());
    stop_if_any(errors)
}

/// [`validate`] para um só campo (e `campo.*`).
pub async fn validate_only<T: Validate + Sync>(cx: &mut Ctx, component: &T, field: &str) -> Result {
    let nested = format!("{field}.");
    let of_field = |key: &String| key == field || key.starts_with(&nested);
    let mut errors = errors_of(component).await?;
    errors.retain(|key, _| of_field(key));
    cx.errors.retain(|key, _| !of_field(key));
    cx.errors.extend(errors.clone());
    stop_if_any(errors)
}

async fn errors_of<T: Validate + Sync>(component: &T) -> Result<Errors> {
    match component.validate().await {
        Ok(()) => Ok(Errors::new()),
        Err(ValidationError::Invalid(invalid)) => {
            Ok(invalid.errors().iter().map(|(field, messages)| (field.clone(), messages.clone())).collect())
        }
        Err(ValidationError::Failed(error)) => Err(error.into()),
    }
}

fn stop_if_any(errors: Errors) -> Result {
    if errors.is_empty() {
        return Ok(());
    }
    Err(Error { status: 422, message: "The given data was invalid.".to_owned(), source: Some(Box::new(errors)) })
}
