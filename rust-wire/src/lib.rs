//! Componentes reativos renderizados no servidor, para qualquer aplicação web em Rust.
//!
//! O estado do componente viaja num *snapshot* assinado dentro da página. O navegador envia as
//! mudanças para a própria URL da página, o servidor renderiza de novo e um cliente WASM (já
//! embutido no crate) aplica a diferença no DOM. Você não escreve JavaScript.
//!
//! # Começo rápido
//!
//! ```toml
//! [dependencies]
//! rust-wire = "0.1"
//! axum = "0.8"
//! serde = { version = "1", features = ["derive"] }
//! tokio = { version = "1", features = ["macros", "rt-multi-thread", "net"] }
//! ```
//!
//! ```no_run
//! use rust_wire::{Component, Ctx};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Default, Serialize, Deserialize, Component)]
//! #[rw(title = "Contador", inline = r#"<div>
//!     <output>{{ self.count }}</output> <small>dobro {{ self.doubled() }}</small>
//!     <button rw:click="increment">+{{ self.step }}</button>
//!     <button rw:click="add(10)">+10</button>
//!     <input rw:model.live="label"> @error("label")<em>{{ message }}</em>@enderror
//!     <button rw:click="save">Salvar</button>
//! </div>"#)]
//! pub struct Counter {
//!     #[url] pub count: i64,       // espelhado em ?count=
//!     #[locked] pub step: i64,     // o navegador nunca altera
//!     pub label: String,
//! }
//!
//! #[rust_wire::actions]
//! impl Counter {
//!     pub fn mount(&mut self, step: Option<i64>) { self.step = step.unwrap_or(1); }
//!     pub fn increment(&mut self) { self.count += self.step; }
//!     pub fn add(&mut self, by: i64) { self.count += by; }
//!     pub fn save(&mut self, cx: &mut Ctx) {
//!         if self.label.is_empty() {
//!             cx.add_error("label", "Informe um nome.");
//!             return;
//!         }
//!         cx.dispatch("saved", (self.count,));
//!         cx.redirect("/pronto");
//!     }
//!     pub fn updated_label(&mut self) { self.label = self.label.chars().take(40).collect(); }
//!     fn doubled(&self) -> i64 { self.count * 2 } // sem `pub`: o navegador não chama
//! }
//!
//! #[tokio::main]
//! async fn main() {
//!     rust_wire::axum::init(std::env::var("RW_KEY").expect("RW_KEY").as_bytes()); // 32 bytes ou mais
//!     let app = axum::Router::new()
//!         .route("/counter", rust_wire::axum::page::<Counter>()) // GET renderiza, POST atualiza
//!         .merge(rust_wire::axum::assets());                      // GET /_rw/<versão>/<arquivo>
//!     let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await.unwrap();
//!     axum::serve(listener, app).await.unwrap();
//! }
//! ```
//!
//! # Templates
//!
//! A view é um arquivo `.rw`, por padrão `views/<nome-em-kebab>.rw` (relativo ao `Cargo.toml`),
//! compilado junto com o programa: toda expressão é Rust, avaliada dentro de um método do
//! componente. Ela precisa ter exatamente um elemento raiz.
//!
//! | Sintaxe | Significado |
//! |---|---|
//! | `{{ expr }}` | saída `Display` com HTML escapado |
//! | `{!! expr !!}` | saída sem escape (só para conteúdo confiável) |
//! | `{{-- texto --}}` | comentário, não gera nada |
//! | `@if(c)` `@elseif(c)` `@else` `@endif` | condicional; `c` pode ser `let Some(x) = &self.user` |
//! | `@foreach(item in iter)` `@endforeach` | laço `for` |
//! | `@error("campo")` ... `@enderror` | aparece se o campo tem erro; dentro há `message` |
//! | `@rw(Tipo, key = expr, nome = expr)` | componente filho |
//! | `@@` | um `@` literal |
//!
//! Sobre `@rw`: sem `key`, a chave é `rw-0`, `rw-1`, ... pela posição no template; dentro de
//! `@foreach` a `key` é obrigatória. Os demais pares são parâmetros do `mount` do filho e só valem
//! na montagem: um filho já montado não é renderizado de novo pelo pai.
//!
//! Limites: argumentos de diretiva não aceitam raw strings nem lifetimes, e uma expressão com `}}`
//! precisa ir para um método. `template!(fn layout(title: &str, body: &str), "views/layout.rw")`
//! gera uma função comum a partir de um `.rw`, útil para o layout (`#[rw(layout = crate::layout)]`).
//!
//! Atributos lidos pelo navegador:
//!
//! - `rw:click`, `rw:submit`, `rw:input`, `rw:change`, `rw:keydown`, `rw:keyup`, `rw:focus`,
//!   `rw:blur`: chamam uma action, como `rw:click="add(10)"` (argumentos são literais JSON; para um
//!   valor do estado use `{{ rust_wire::json(&self.id) }}`). Modificadores: `.prevent`, `.stop`,
//!   `.self`, `.enter`, `.escape`, `.space`, `.tab`.
//! - `rw:model="campo"`: vai junto na próxima requisição; `.live` envia 150 ms após digitar,
//!   `.blur` envia no `change`. O valor é preenchido pelo cliente ao carregar a página. O que for
//!   digitado enquanto uma requisição está no ar não é sobrescrito pela resposta.
//! - `rw:key`: identifica um item de lista entre renderizações.
//! - `rw:loading` (mostra durante a requisição), `rw:loading.class="a b"` e
//!   `rw:loading.attr="disabled"` (este só em requisições que chamam uma action ou evento).
//! - `rw:ignore`: o conteúdo do elemento não é mais alterado.
//!
//! # Actions
//!
//! Dentro de `#[rust_wire::actions] impl`, todo método `pub` com `self` pode ser chamado pelo
//! navegador, `async` ou não. **Trate os argumentos como entrada não confiável.**
//!
//! - Retorno: `()` ou `Result<(), E>`; qualquer erro com `Display` funciona com `?`. Outros tipos de
//!   retorno não compilam.
//! - Um parâmetro `&mut Ctx` é injetado ([`Ctx`]: erros, eventos, redirect, `skip_render`, request
//!   do host); os demais vêm da chamada, com strings convertidas (`"5"` cabe em `i64`, `""` em
//!   `Option`).
//! - Nomes reservados: `mount([cx,] params...)`, `updated([cx,] path: &str)` e
//!   `updated_<campo>([cx])`.
//! - `#[on("evento")]` faz da action um ouvinte do que outro componente envia com
//!   [`Ctx::dispatch`]. O navegador também recebe cada evento como `CustomEvent` em `window`.
//! - Parâmetros de montagem (da rota, ou do `@rw`) são atribuídos aos campos de mesmo nome e depois
//!   oferecidos ao `mount`. Os campos `#[url]` são preenchidos pela query string **depois** do
//!   `mount`, no GET da página. `#[url(alias = "q")]` muda o nome da chave.
//!
//! Atributos do derive: `view`, `inline`, `name`, `title`, `layout`. Campos não podem usar
//! `serde(rename)`, `rename_all` nem `flatten`.
//!
//! # Modelo de segurança
//!
//! - O estado é visível no navegador: o snapshot é **assinado** (HMAC-SHA256), não cifrado. Não
//!   guarde segredos em campos do componente.
//! - Estado adulterado é recusado (419). Campos `#[locked]` não podem ser alterados (403); todos os
//!   outros podem, então valide.
//! - O snapshot é preso a host, caminho e query da página, e a atualização é um POST para essa mesma
//!   URL: os middlewares da rota (autenticação, autorização) protegem a página **e** as actions.
//! - CSRF, sem precisar de sessão: o POST exige o cabeçalho `X-RW`, e `Sec-Fetch-Site` e `Origin`,
//!   quando presentes, precisam ser da mesma origem (403). Um proxy precisa preservar o `Host`.
//! - Há limites de tamanho e de quantidade por requisição (413, veja [`MAX_BODY`]).
//!
//! # Adaptadores
//!
//! - `axum` (feature padrão, axum 0.8): veja o módulo `axum`. Faça o `merge` de `assets()` no router
//!   raiz.
//! - `laravel` (laravel-rust 0.2): `default-features = false, features = ["laravel"]`; veja o módulo
//!   `laravel`.
//!
//! # Testes
//!
//! [`testing::Tester`] executa um componente sem HTTP:
//!
//! ```
//! use rust_wire::testing::Tester;
//! use serde_json::json;
//! # #[derive(Default, serde::Serialize, serde::Deserialize, rust_wire::Component)]
//! # #[rw(inline = "<div>{{ self.count }}</div>")]
//! # struct Counter { count: i64, step: i64 }
//! # #[rust_wire::actions]
//! # impl Counter {
//! #     pub fn mount(&mut self, step: i64) { self.step = step; }
//! #     pub fn increment(&mut self) { self.count += self.step; }
//! # }
//! # #[tokio::main]
//! # async fn main() {
//! let mut counter = Tester::<Counter>::mount(json!({ "step": 2 })).await;
//! counter.call("increment", json!([])).await;
//! assert_eq!(counter.state()["count"], 2);
//! assert!(counter.html().contains(">2</div>"));
//! # }
//! ```
#![warn(missing_docs)]

use std::any::Any;
use std::fmt::Display;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;

mod context;
#[doc(hidden)]
pub mod engine;
mod render;
mod snapshot;
pub mod testing;

#[cfg(feature = "axum")]
pub mod axum;
#[cfg(feature = "laravel")]
pub mod laravel;

pub use context::{Args, Ctx, Dispatch};
pub use engine::{MAX_BODY, page, update};
#[doc(hidden)]
pub use render::__private;
pub use render::{Render, escape, json};
pub use rust_wire_macros::{Component, actions, template};

/// O resultado de actions, hooks e da renderização.
pub type Result<T = ()> = std::result::Result<T, Error>;
/// Erros de validação: do campo para as mensagens.
pub type Errors = std::collections::BTreeMap<String, Vec<String>>;
/// Um future em `Box` que pode trocar de thread.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Uma requisição que falhou. De propósito não implementa `Display` nem `std::error::Error`, para que
/// qualquer erro possa ser convertido nela com `?`.
#[derive(Debug)]
pub struct Error {
    /// Status HTTP.
    pub status: u16,
    /// O que deu errado.
    pub message: String,
    /// O erro original.
    pub source: Option<Box<dyn Any + Send + Sync>>,
}

impl Error {
    /// Um erro respondido com `status`.
    pub fn http(status: u16, message: impl Into<String>) -> Self {
        Self { status, message: message.into(), source: None }
    }
}

impl<E: Display + Send + Sync + 'static> From<E> for Error {
    fn from(error: E) -> Self {
        Self { status: 500, message: error.to_string(), source: Some(Box::new(error)) }
    }
}

/// O que o motor precisa de uma requisição HTTP. Montado por um adaptador.
pub struct Req {
    /// Valor do cabeçalho `Host`.
    pub host: String,
    /// Caminho, como foi requisitado.
    pub path: String,
    /// Query sem decodificar, `""` se não houver.
    pub query: String,
    /// Cabeçalho `Origin`.
    pub origin: Option<String>,
    /// Cabeçalho `Sec-Fetch-Site`.
    pub fetch_site: Option<String>,
    /// Se o cabeçalho `X-RW` está presente.
    pub marked: bool,
    /// Token de CSRF entregue ao navegador, `""` = nenhum.
    pub csrf: String,
    /// URL base dos arquivos do cliente, sem barra no fim, como `/_rw/0.1.0`.
    pub assets: String,
    /// Chave do HMAC, com pelo menos 32 bytes.
    pub key: Vec<u8>,
    /// O valor que `cx.host::<T>()` devolve.
    pub host_request: Arc<dyn Any + Send + Sync>,
}

/// O que o adaptador responde.
#[derive(Debug)]
pub enum Reply {
    /// Uma página.
    Html(String),
    /// A resposta de uma atualização.
    Json(String),
    /// Um redirect no GET da página.
    Redirect(String),
}

/// A versão do crate, que faz parte das URLs dos arquivos do cliente.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Um dos arquivos embutidos do cliente: `(content type, bytes)`.
pub fn asset(file: &str) -> Option<(&'static str, &'static [u8])> {
    const JS: &str = "text/javascript; charset=utf-8";
    Some(match file {
        "rw.js" => (JS, include_bytes!("../assets/rw.js")),
        "rw.css" => ("text/css; charset=utf-8", include_bytes!("../assets/rw.css")),
        "rust_wire_client.js" => (JS, include_bytes!("../assets/rust_wire_client.js")),
        "rust_wire_client_bg.wasm" => ("application/wasm", include_bytes!("../assets/rust_wire_client_bg.wasm")),
        _ => return None,
    })
}

/// A entrada de atualização de um tipo de componente.
pub type UpdateFn = fn(engine::UpdateRequest) -> BoxFuture<'static, Result<engine::Updated>>;

/// Um componente. Implementado por `#[derive(Component)]`.
pub trait Component: Actions + Default + Serialize + DeserializeOwned + Send + Sync + 'static {
    /// Nome usado nos snapshots e em `dispatch_to`.
    const NAME: &'static str;
    /// Título da página.
    const TITLE: &'static str = "";
    /// Campos que o navegador não pode alterar.
    const LOCKED: &'static [&'static str] = &[];
    /// `(campo, chave)` espelhados na query string.
    const URL: &'static [(&'static str, &'static str)] = &[];

    /// O documento em volta de um componente de página.
    fn layout(title: &str, body: &str) -> String {
        render::bare_document(title, body)
    }

    /// Escreve a view no fim de `out`.
    fn render(&self, cx: &mut Render, out: &mut String) -> impl Future<Output = Result> + Send;

    /// A entrada de atualização do componente chamado `name`, se for este ou um aninhado (em qualquer
    /// nível) na view: uma rota só atualiza o que ela consegue renderizar.
    fn find(name: &str, depth: u8) -> Option<UpdateFn>;
}

/// O comportamento de um componente. Implementado por `#[rust_wire::actions]`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no `#[rust_wire::actions]` impl block",
    note = "add `#[rust_wire::actions] impl {Self} {{}}` next to the component"
)]
pub trait Actions: Sized + Send {
    /// `(evento, método)` de cada `#[on("evento")]`.
    const LISTENERS: &'static [(&'static str, &'static str)] = &[];

    /// Executa o `mount` do componente.
    fn mount(&mut self, cx: &mut Ctx, args: Args) -> impl Future<Output = Result> + Send {
        let _ = (cx, args);
        async { Ok(()) }
    }

    /// Executa os hooks `updated` para `path`.
    fn updated(&mut self, cx: &mut Ctx, path: &str) -> impl Future<Output = Result> + Send {
        let _ = (cx, path);
        async { Ok(()) }
    }

    /// Chama uma action. `false` quer dizer que ela não existe.
    fn call(&mut self, cx: &mut Ctx, method: &str, args: Args) -> impl Future<Output = Result<bool>> + Send {
        let _ = (cx, method, args);
        async { Ok(false) }
    }
}
