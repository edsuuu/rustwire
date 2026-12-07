//! Macros procedurais do `rust-wire`. Use-as através daquele crate.

use proc_macro::TokenStream;

mod actions;
mod component;
mod template;

/// Implementa `Component` e compila a view `.rw`.
///
/// ```
/// #[derive(Default, serde::Serialize, serde::Deserialize, rust_wire::Component)]
/// #[rw(inline = "<p>{{ self.user_id }}</p>")]
/// struct Profile {
///     #[locked]
///     user_id: i64,
/// }
/// #[rust_wire::actions]
/// impl Profile {}
/// ```
///
/// `#[locked]` e `#[url]` usam o nome do campo em Rust, então o serde não pode renomear campos:
///
/// ```compile_fail
/// #[derive(Default, serde::Serialize, serde::Deserialize, rust_wire::Component)]
/// #[rw(inline = "<p>{{ self.user_id }}</p>")]
/// struct Profile {
///     #[locked]
///     #[serde(rename = "id")]
///     user_id: i64,
/// }
/// #[rust_wire::actions]
/// impl Profile {}
/// ```
#[proc_macro_derive(Component, attributes(rw, locked, url))]
pub fn derive_component(input: TokenStream) -> TokenStream {
    component::derive(input.into()).into()
}

/// Vai no `impl` do componente: os métodos `pub` com `self` viram actions.
#[proc_macro_attribute]
pub fn actions(attribute: TokenStream, item: TokenStream) -> TokenStream {
    actions::expand(attribute.into(), item.into()).into()
}

/// `rust_wire::template!(vis fn nome(args..), "caminho")`: uma função gerada a partir de um `.rw`.
#[proc_macro]
pub fn template(input: TokenStream) -> TokenStream {
    template::expand(input.into()).into()
}
