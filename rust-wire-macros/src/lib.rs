//! Procedural macros of `rust-wire`. Use them through that crate.

use proc_macro::TokenStream;

mod actions;
mod component;
mod template;

/// `#[derive(Component)]`.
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
/// `#[locked]` and `#[url]` go by the Rust field name, so serde may not rename fields:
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

/// `#[rust_wire::actions] impl ..`.
#[proc_macro_attribute]
pub fn actions(attribute: TokenStream, item: TokenStream) -> TokenStream {
    actions::expand(attribute.into(), item.into()).into()
}

/// `rust_wire::template!(vis fn name(args..), "path")`.
#[proc_macro]
pub fn template(input: TokenStream) -> TokenStream {
    template::expand(input.into()).into()
}
