# rust-wire

[English](README.md)

> **ALPHA — experimental, não use em produção.** A API e o protocolo podem mudar em qualquer
> versão.

Componentes reativos renderizados no servidor, para aplicações web em Rust.

O estado do componente viaja num *snapshot* assinado dentro da página. O navegador envia as mudanças
para a própria URL da página, o servidor renderiza de novo e um cliente WASM (já embutido no crate)
aplica a diferença no DOM. Você não escreve JavaScript.

Requer Rust 1.99 ou mais novo.

| Crate | O que é |
| --- | --- |
| `rust-wire` | Componentes, motor, segurança, erros, testes. Não conhece framework web. |
| `rust-wire-axum` | Adaptador do axum 0.8 |
| `rust-wire-laravel` | Adaptador do laravel-rust 0.2 |
| `rust-wire-macros` | As macros, usadas através do `rust-wire` |

## Começo rápido (axum)

> Enquanto os crates não estiverem no crates.io, use
> `{ git = "https://github.com/edsuuu/rustwire" }` no lugar da versão.

```toml
[dependencies]
rust-wire = "=0.2.0-alpha.1"
rust-wire-axum = "=0.2.0-alpha.1"
axum = "0.8"
serde = { version = "1", features = ["derive"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread", "net"] }
```

`views/counter.rw`:

```html
<div>
    <output>{{ self.count }}</output> <small>doubled {{ self.calculate_doubled() }}</small>
    <button rw:click="increment">+{{ self.step }}</button>
    <button rw:click="add(10)">+10</button>
    <input rw:model.live="label"> @error("label")<em>{{ message }}</em>@enderror
    <button rw:click="save">Save</button>
</div>
```

`views/layout.rw` (o motor insere o CSS antes de `</head>` e o script antes de `</body>`):

```html
<!doctype html><html><head><title>{{ title }}</title></head><body>{!! body !!}</body></html>
```

`src/main.rs`:

```rust
use rust_wire::{Component, ComponentContext};
use rust_wire_axum::AxumAdapter;
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(view = "views/counter.rw", title = "Counter", layout = crate::render_layout)]
pub struct Counter {
    #[url] pub count: i64,       // espelhado em ?count=
    #[locked] pub step: i64,     // o navegador nunca altera
    pub label: String,
}

#[rust_wire::actions]
impl Counter {
    pub fn mount(&mut self, step: Option<i64>) { self.step = step.unwrap_or(1); }
    pub fn increment(&mut self) { self.count += self.step; }
    pub fn add(&mut self, by: i64) { self.count += by; }
    pub fn save(&mut self, context: &mut ComponentContext) {
        if self.label.is_empty() {
            context.add_error("label", "Give it a name.");
            return;
        }
        context.dispatch("saved", (self.count,));
        context.redirect("/done");
    }
    pub fn updated_label(&mut self) { self.label = self.label.chars().take(40).collect(); }
    fn calculate_doubled(&self) -> i64 { self.count * 2 } // sem `pub`: o navegador não chama
}

rust_wire::template!(pub fn render_layout(title: &str, body: &str), "views/layout.rw");

#[tokio::main]
async fn main() {
    AxumAdapter::initialize(std::env::var("RW_KEY").expect("RW_KEY").as_bytes()); // 32 bytes ou mais
    let router = axum::Router::new()
        .route("/counter", AxumAdapter::create_page_route::<Counter>()) // GET renderiza, POST atualiza
        // .route_layer(your_authentication)  <- protege a página E as atualizações
        .merge(AxumAdapter::create_asset_router());                     // no router raiz
    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await.unwrap();
    axum::serve(listener, router).await.unwrap();
}
```

## laravel-rust

```toml
[dependencies]
rust-wire = "=0.2.0-alpha.1"
rust-wire-laravel = "=0.2.0-alpha.1"
laravel-rust = "0.2"
serde = { version = "1", features = ["derive"] }
```

Os componentes são iguais. Mudam o registro e a validação:

```rust
use laravel::validation::Validate;
use rust_wire::{Component, ComponentContext, Result};
use rust_wire_laravel::{ComponentHandler, ComponentRoutes, ComponentValidator};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize, Validate, Component)]
#[rw(title = "Contact")] // views/contact.rw
pub struct Contact {
    #[validate(required, email)]
    pub email: String,
}

#[rust_wire::actions]
impl Contact {
    pub async fn updated_email(&mut self, context: &mut ComponentContext) -> Result {
        ComponentValidator::validate_field(context, &*self, "email").await
    }

    pub async fn send(&mut self, context: &mut ComponentContext) -> Result {
        ComponentValidator::validate_component(context, &*self).await?; // preenche os erros e interrompe
        self.email.clear();
        Ok(())
    }
}

// no bootstrap: providers.add(rust_wire_laravel::Provider);  serve os arquivos do cliente
fn register_web_routes(route: &mut laravel::routing::Router) {
    // GET e POST, com o middleware `web`
    route.register_component_route("/contact", ComponentHandler::handle_component::<Contact>);
}
```

- Não há inicialização: a chave de assinatura é a `APP_KEY`, e o CSRF da sessão é enviado
  automaticamente.
- Os arquivos do cliente ficam em `/vendor/rust-wire`; a aplicação precisa estar na raiz do domínio.

## Templates `.rw`

Compilados junto com o programa; toda expressão é Rust (`self.field`, `self.method()`). A view tem
exatamente um elemento raiz. O caminho padrão é `views/<nome-em-kebab>.rw`.

| Sintaxe | Significado |
| --- | --- |
| `{{ expression }}` | saída com HTML escapado |
| `{!! expression !!}` | saída sem escape (só para conteúdo confiável) |
| `{{-- text --}}` | comentário |
| `@if(c)` `@elseif(c)` `@else` `@endif` | condicional (`c` pode ser `let Some(user) = &self.user`) |
| `@foreach(item in iterator)` `@endforeach` | laço |
| `@error("field")` ... `@enderror` | aparece se há erro; dentro há `message` |
| `@rw(Type, key = expression, name = expression)` | componente filho |
| `@@` | `@` literal |

- Sem `key`, `@rw` usa `rw-0`, `rw-1`, ...; dentro de `@foreach` a `key` é obrigatória.
- Parâmetros de um filho só valem na montagem.
- Argumentos de diretiva não aceitam raw strings nem lifetimes; expressões com `}}` vão para um método.

Atributos no HTML:

| Atributo | Efeito |
| --- | --- |
| `rw:click` `rw:submit` `rw:input` `rw:change` `rw:keydown` `rw:keyup` `rw:focus` `rw:blur` | chamam uma action: `rw:click="add(10)"` (argumentos em JSON). Modificadores: `.prevent` `.stop` `.self` `.enter` `.escape` `.space` `.tab` |
| `rw:model` / `.live` / `.blur` | liga um campo: na próxima requisição / 150 ms após digitar / no `change` |
| `rw:key` | identifica um item de lista |
| `rw:loading` | visível durante a requisição |
| `rw:loading.class="a b"` | classes durante a requisição |
| `rw:loading.attr="disabled"` | atributo durante requisições que chamam uma action ou evento |
| `rw:ignore` | o conteúdo não é mais alterado |

O valor de um campo com `rw:model` é preenchido pelo cliente ao carregar. O que for digitado enquanto
uma requisição está no ar não é sobrescrito pela resposta.

## Actions

- Todo método `pub` com `self` dentro de `#[rust_wire::actions]` pode ser chamado pelo navegador,
  `async` ou não. **Argumentos são entrada não confiável.**
- Retornam `()` ou `Result<(), E>`; `?` funciona com qualquer erro que tenha `Display`.
- `&mut ComponentContext` é injetado: `add_error`, `dispatch`, `dispatch_to`, `redirect`,
  `skip_render`, `get_host_request`.
- Reservados: `mount`, `updated(path)`, `updated_<campo>`.
- `#[on("event")]` ouve eventos de outros componentes.
- Parâmetros da rota ou do `@rw` preenchem campos de mesmo nome e vão para o `mount`. Campos `#[url]`
  são preenchidos pela query string **depois** do `mount`.
- Campos não podem usar `serde(rename)`, `rename_all` nem `flatten`.

## Erros

Toda falha é um `WireError`: `Request`, `Security`, `Component`, `Configuration` ou `Application`,
cada um com seu status HTTP. Mensagens de configuração e da aplicação nunca chegam ao navegador (com
o `APP_DEBUG` do laravel ligado, a página de debug do framework as mostra).

Para recusar uma action a quem não tem permissão, devolva um erro nomeado (HTTP 403):

```rust
return Err(SecurityError::Forbidden { reason: "Only administrators can publish.".into() }.into());
```

## Segurança

- O snapshot é **assinado** (HMAC-SHA256), não cifrado: o navegador lê o estado. Não guarde segredos.
- Estado adulterado: 419. Campo `#[locked]`: 403. Os demais campos podem ser alterados, então valide.
- O snapshot é preso a host, caminho e query, e as atualizações vão para a mesma URL da página: os
  middlewares da rota protegem também as actions.
- CSRF sem sessão: exige `X-RW`; `Sec-Fetch-Site` e `Origin`, se presentes, precisam ser da mesma
  origem. Um proxy precisa preservar o `Host`. No axum, um token próprio pode ser entregue pela
  extensão `rust_wire_axum::CsrfToken`.
- Tamanho e quantidade por requisição são limitados (413).

## Testes

```rust
use rust_wire::testing::ComponentTester;
use serde_json::json;

let mut counter = ComponentTester::<Counter>::mount_component(json!({ "step": 2 })).await;
counter.call_action("increment", json!([])).await;
assert_eq!(counter.get_state()["count"], 2);
```

Também há `set_property`, `get_html`, `get_errors`, `get_redirect` e `get_dispatched_events`.

## Aplicações de exemplo

```sh
# axum: http://127.0.0.1:3000
RW_KEY=a-secret-key-with-at-least-32-characters cargo run -p axum-app

# laravel-rust: http://127.0.0.1:8000/counter e /contact
cd examples/laravel-app   # o .env é lido da pasta atual
cp .env.example .env
cargo run -- key:generate
cargo run -- serve
```

## Desenvolvimento

O cliente fica em `crates/rust-wire-client/` e os artefatos compilados são versionados em
`crates/rust-wire/assets/`. Depois de alterá-lo, rode `sh crates/rust-wire-client/build.sh` (precisa
do alvo `wasm32-unknown-unknown` e do `wasm-bindgen-cli` na versão fixada no `Cargo.toml` dele).

`crates/rust-wire-laravel/assets` é um link simbólico para esses arquivos; no Windows, clone com
`core.symlinks=true`. Veja [ARCHITECTURE.md](ARCHITECTURE.md) (em inglês).

## Licença

MIT.
