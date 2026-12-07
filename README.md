# rust-wire

Componentes reativos renderizados no servidor, para qualquer aplicação web em Rust.

O estado do componente viaja num *snapshot* assinado dentro da página. O navegador envia as mudanças
para a própria URL da página, o servidor renderiza de novo e um cliente WASM (já embutido no crate)
aplica a diferença no DOM. Você não escreve JavaScript.

Requer Rust 1.99 ou mais novo.

## Começo rápido (axum)

> Enquanto o pacote não estiver no crates.io, use
> `rust-wire = { git = "https://github.com/edsuuu/rustwire" }` no lugar de `"0.1"`.

```toml
[dependencies]
rust-wire = "0.1"
axum = "0.8"
serde = { version = "1", features = ["derive"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread", "net"] }
```

`views/counter.rw`:

```html
<div>
    <output>{{ self.count }}</output> <small>dobro {{ self.doubled() }}</small>
    <button rw:click="increment">+{{ self.step }}</button>
    <button rw:click="add(10)">+10</button>
    <input rw:model.live="label"> @error("label")<em>{{ message }}</em>@enderror
    <button rw:click="save">Salvar</button>
</div>
```

`views/layout.rw` (o motor insere o CSS antes de `</head>` e o script antes de `</body>`):

```html
<!doctype html><html><head><title>{{ title }}</title></head><body>{!! body !!}</body></html>
```

`src/main.rs`:

```rust
use rust_wire::{Component, Ctx};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(view = "views/counter.rw", title = "Contador", layout = crate::layout)]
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
    pub fn save(&mut self, cx: &mut Ctx) {
        if self.label.is_empty() {
            cx.add_error("label", "Informe um nome.");
            return;
        }
        cx.dispatch("saved", (self.count,));
        cx.redirect("/pronto");
    }
    pub fn updated_label(&mut self) { self.label = self.label.chars().take(40).collect(); }
    fn doubled(&self) -> i64 { self.count * 2 } // sem `pub`: o navegador não chama
}

rust_wire::template!(pub fn layout(title: &str, body: &str), "views/layout.rw");

#[tokio::main]
async fn main() {
    rust_wire::axum::init(std::env::var("RW_KEY").expect("RW_KEY").as_bytes()); // 32 bytes ou mais
    let app = axum::Router::new()
        .route("/counter", rust_wire::axum::page::<Counter>()) // GET renderiza, POST atualiza
        // .route_layer(sua_autenticacao)  <- protege a página E as atualizações
        .merge(rust_wire::axum::assets());                      // no router raiz
    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
```

## laravel-rust

```toml
[dependencies]
rust-wire = { version = "0.1", default-features = false, features = ["laravel"] }
laravel-rust = "0.2"
serde = { version = "1", features = ["derive"] }
```

Os componentes são iguais. Mudam o registro e a validação:

```rust
use laravel::validation::Validate;
use rust_wire::laravel::{Routes, page, validate, validate_only};
use rust_wire::{Component, Ctx, Result};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize, Validate, Component)]
#[rw(title = "Contato")] // views/contact.rw
pub struct Contact {
    #[validate(required, email)]
    pub email: String,
}

#[rust_wire::actions]
impl Contact {
    pub async fn updated_email(&mut self, cx: &mut Ctx) -> Result {
        validate_only(cx, &*self, "email").await
    }

    pub async fn send(&mut self, cx: &mut Ctx) -> Result {
        validate(cx, &*self).await?; // preenche os erros e interrompe a action
        self.email.clear();
        Ok(())
    }
}

// no bootstrap: providers.add(rust_wire::laravel::Provider);  serve os arquivos do cliente
fn web(route: &mut laravel::routing::Router) {
    route.rw("/contact", page::<Contact>); // GET e POST, com o middleware `web`
}
```

- Não há `init`: a chave de assinatura é a `APP_KEY`, e o CSRF da sessão é enviado automaticamente.
- Os arquivos do cliente ficam em `/vendor/rust-wire`; a aplicação precisa estar na raiz do domínio.

## Templates `.rw`

Compilados junto com o programa; toda expressão é Rust (`self.campo`, `self.metodo()`). A view tem
exatamente um elemento raiz. O caminho padrão é `views/<nome-em-kebab>.rw`.

| Sintaxe | Significado |
|---|---|
| `{{ expr }}` | saída com HTML escapado |
| `{!! expr !!}` | saída sem escape (só para conteúdo confiável) |
| `{{-- texto --}}` | comentário |
| `@if(c)` `@elseif(c)` `@else` `@endif` | condicional (`c` pode ser `let Some(x) = &self.user`) |
| `@foreach(item in iter)` `@endforeach` | laço |
| `@error("campo")` ... `@enderror` | aparece se há erro; dentro há `message` |
| `@rw(Tipo, key = expr, nome = expr)` | componente filho |
| `@@` | `@` literal |

- Sem `key`, `@rw` usa `rw-0`, `rw-1`, ...; dentro de `@foreach` a `key` é obrigatória.
- Parâmetros de um filho só valem na montagem.
- Argumentos de diretiva não aceitam raw strings nem lifetimes; expressões com `}}` vão para um método.

Atributos no HTML:

| Atributo | Efeito |
|---|---|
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
- Retornam `()` ou `Result<(), E>`.
- `&mut Ctx` é injetado: `add_error`, `dispatch`, `dispatch_to`, `redirect`, `skip_render`,
  `host::<T>()`.
- Reservados: `mount`, `updated(path)`, `updated_<campo>`.
- `#[on("evento")]` ouve eventos de outros componentes.
- Parâmetros da rota ou do `@rw` preenchem campos de mesmo nome e vão para o `mount`. Campos `#[url]`
  são preenchidos pela query string **depois** do `mount`.
- Campos não podem usar `serde(rename)`, `rename_all` nem `flatten`.

## Segurança

- O snapshot é **assinado** (HMAC-SHA256), não cifrado: o navegador lê o estado. Não guarde segredos.
- Estado adulterado: 419. Campo `#[locked]`: 403. Os demais campos podem ser alterados, então valide.
- O snapshot é preso a host, caminho e query, e as atualizações vão para a mesma URL da página: os
  middlewares da rota protegem também as actions.
- CSRF sem sessão: exige `X-RW`; `Sec-Fetch-Site` e `Origin`, se presentes, precisam ser da mesma
  origem. Um proxy precisa preservar o `Host`. Um token próprio pode ser entregue pela extensão
  `rust_wire::axum::CsrfToken`.
- Tamanho e quantidade por requisição são limitados (413).

## Testes

```rust
use rust_wire::testing::Tester;
use serde_json::json;

let mut counter = Tester::<Counter>::mount(json!({ "step": 2 })).await;
counter.call("increment", json!([])).await;
assert_eq!(counter.state()["count"], 2);
```

Também há `set`, `html`, `errors`, `redirect` e `dispatched`.

## Demos

```sh
# axum: http://127.0.0.1:3000
RW_KEY=uma-chave-secreta-com-pelo-menos-32-caracteres cargo run -p rust-wire --example demo

# laravel-rust: http://127.0.0.1:8000/counter e /contact
cd demo-laravel   # o .env é lido da pasta atual
cp .env.example .env
cargo run -- key:generate
cargo run -- serve
```

## Desenvolvimento

O cliente fica em `client/` e os artefatos compilados são versionados em `rust-wire/assets/`. Depois
de alterá-lo, rode `sh client/build.sh` (precisa do alvo `wasm32-unknown-unknown` e do
`wasm-bindgen-cli` na mesma versão fixada em `client/Cargo.toml`).

## Licença

MIT.
