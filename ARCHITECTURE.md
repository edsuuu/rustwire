# RustWire architecture

> Release `0.2.0-alpha.1`. **Alpha, not for production.**

## 1. Crates

A crate exists only when it needs its own dependencies or its own compilation target.
Everything else is a module.

| Crate | Responsibility | Depends on |
| --- | --- | --- |
| `rust-wire` | Components, engine, security, errors, testing. Knows no web framework. | `rust-wire-macros` |
| `rust-wire-macros` | `derive(Component)`, `#[actions]`, `.rw` compiler (must be a proc-macro crate) | `syn`, `quote` |
| `rust-wire-axum` | axum adapter | `rust-wire`, `axum` |
| `rust-wire-laravel` | laravel-rust adapter | `rust-wire`, `laravel-rust` |
| `rust-wire-client` | Browser code (WASM target, not published; build output is committed) | `web-sys` |

Dependencies point one way: adapter -> `rust-wire` -> `rust-wire-macros`.

`rust-wire-laravel/assets` is a symbolic link to `rust-wire/assets`: `laravel::embed!` needs the files
inside the crate, and packaging copies them. A Windows checkout needs `core.symlinks=true`.

## 2. Folders

```
crates/
  rust-wire/src/
    lib.rs                      module list and public re-exports only
    component/                  what an application author touches
      component.rs              trait Component
      actions.rs                trait Actions
      component_context.rs      ComponentContext
      action_arguments.rs       ActionArguments
      dispatched_event.rs       DispatchedEvent
    http/                       framework-neutral request and response
      wire_request.rs           WireRequest
      wire_response.rs          WireResponse
    engine/                     the lifecycle
      page_renderer.rs          PageRenderer     (GET)
      update_processor.rs       UpdateProcessor  (POST)
      component_mounter.rs      ComponentMounter
    state/
      snapshot.rs               Snapshot, SnapshotMemo
      property_updater.rs       PropertyUpdater
      query_string.rs           QueryString
    security/
      snapshot_signer.rs        SnapshotSigner
      cross_site_guard.rs       CrossSiteGuard
      request_limits.rs         RequestLimits
    view/
      view_renderer.rs          ViewRenderer
      html_escaper.rs           HtmlEscaper
      html_document.rs          HtmlDocument
    assets/client_assets.rs     ClientAssets
    error/                      see section 3
    testing/component_tester.rs ComponentTester
  rust-wire-macros/src/
    component/  actions/  template/ (template_parser.rs, code_generator.rs)
  rust-wire-axum/src/           axum_adapter.rs (AxumAdapter), csrf_token.rs (CsrfToken)
  rust-wire-laravel/src/        provider.rs, component_routes.rs, component_handler.rs,
                                component_validator.rs
  rust-wire-client/src/
    events/  models/  requests/  dom/
examples/
  axum-app/src/components/      one component per file
  laravel-app/src/components/
```

## 3. Errors

One public type, `WireError`, split by who caused the failure. Every variant is named, carries its
data, and knows its HTTP status. Configuration and application messages never reach the browser.

| Group | Variant | Status |
| --- | --- | --- |
| `RequestError` | `MalformedPayload` | 400 |
| | `PayloadTooLarge`, `TooManyUpdates` | 413 |
| `SecurityError` | `CrossSiteRequest`, `LockedProperty`, `Forbidden` (returned by your actions) | 403 |
| | `TamperedSnapshot`, `SnapshotFromAnotherPage`, `OutdatedSnapshot` | 419 |
| `ComponentError` | `UnknownComponent`, `UnknownAction`, `UnknownListener`, `UnknownProperty` | 404 |
| | `InvalidPropertyValue`, `InvalidActionArgument`, `ValidationFailed` | 422 |
| `ConfigurationError` | `MissingSigningKey`, `DuplicateChildKey`, `NestingTooDeep`, `UnnamedChildParameter`, `StateIsNotAnObject`, `MissingRootElement` | 500 |
| `ApplicationError` | anything returned by an action with `?` (a struct, not an enum) | 500 |

`ValidationFailed` is how an action or hook stops on invalid input: the engine moves its errors to the
component's error bag and carries on. `WireError` is an enum with one variant per group and
deliberately implements neither `Display` nor `std::error::Error`, so that `?` accepts any error. An
action cannot pick its own HTTP status; on laravel, `abort` errors keep theirs. With laravel's
`APP_DEBUG` on, the framework's debug page shows internal messages.

## 4. Code standard

- English only: code, comments and API.
- No abbreviations: `context` (not `cx`), `request` (not `req`), `element`, `attribute`, `error`.
- Functions start with a verb and say what they do: `find_component_root_element`,
  `read_model_value`, `apply_server_response`, `verify_snapshot_signature`.
- Behaviour lives in a type (`struct` + `impl`), one main type per file, file named after the type.
  Free functions only where Rust requires them (proc-macro entry points, `main`, tests and their
  helpers). `new` constructors keep their conventional name. The hooks an application writes keep
  their names: `mount`, `updated`, `updated_<field>`.
- `lib.rs` and `mod.rs` hold no logic.
- Enforced by `cargo fmt` and `clippy -D warnings`, including `clippy::min_ident_chars`.
- The `rw` in `.rw`, `rw:click` and `@rw` is the product prefix and stays.

## 5. Breaking changes from 0.1.0

| 0.1.0 | 0.2.0 |
| --- | --- |
| `Ctx` (`cx`) | `ComponentContext` (`context`) |
| `Args`, `Req`, `Reply`, `Render` | `ActionArguments`, `WireRequest`, `WireResponse`, `ViewRenderer` |
| `Tester` | `ComponentTester` |
| `Error` (status + text) | `WireError` |
| features `axum` / `laravel` | crates `rust-wire-axum` / `rust-wire-laravel` |
| `Error::http(status, text)` | removed: use a named variant |
| `Dispatch` (`.args`) | `DispatchedEvent` (`.arguments`) |
| `UpdateFn` | `UpdateHandler` |
| `page`, `update`, `asset`, `VERSION`, `MAX_BODY` | `PageRenderer::render_page`, `UpdateProcessor::process_update`, `ClientAssets::find_file`, `ClientAssets::VERSION`, `RequestLimits::MAXIMUM_BODY_BYTES` |
| `escape`, `json` | `HtmlEscaper::escape_text`, `HtmlEscaper::encode_json` |
| `Req.marked`, `.csrf`, `.assets`, `.key` | `WireRequest.has_wire_header`, `.csrf_token`, `.assets_url`, `.signing_key` |
| `Component::layout`, `::find` | `wrap_in_layout`, `find_update_handler` |
| `Actions::mount`, `::updated`, `::call` | `mount_component`, `run_updated_hooks`, `call_action` |
| `cx.id()`, `.host()`, `.errors()` | `get_id`, `get_host_request`, `get_errors` |
| `Args::take`, `Render::error`, `::child` | `take_argument`, `get_error`, `render_child` |
| `Tester::mount`, `call`, `set`, `state`, `html`, `errors`, `redirect`, `dispatched` | `mount_component`, `call_action`, `set_property`, `get_state`, `get_html`, `get_errors`, `get_redirect`, `get_dispatched_events` |
| `axum::init`, `page`, `assets` | `AxumAdapter::initialize`, `create_page_route`, `create_asset_router` |
| `route.rw(uri, laravel::page::<C>)` | `route.register_component_route(uri, ComponentHandler::handle_component::<C>)` |
| `laravel::validate`, `validate_only` | `ComponentValidator::validate_component`, `validate_field` |
