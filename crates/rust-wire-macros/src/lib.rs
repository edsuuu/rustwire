//! Procedural macros of `rust-wire`. Use them through that crate.
//!
//! > **ALPHA: experimental, do not use in production.**

use proc_macro::TokenStream;

mod actions;
mod component;
mod template;

/// Implements `Component` and compiles the `.rw` view.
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
/// `#[locked]` and `#[url]` use the field's Rust name, so serde cannot rename fields:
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
    component::ComponentDerive::derive_component(input.into()).into()
}

/// Goes on the component's `impl`: the `pub` methods with `self` become actions.
#[proc_macro_attribute]
pub fn actions(attribute: TokenStream, item: TokenStream) -> TokenStream {
    actions::ActionsExpander::expand_actions(attribute.into(), item.into()).into()
}

/// `rust_wire::template!(visibility fn name(arguments..), "path")`: a function generated from a `.rw`.
#[proc_macro]
pub fn template(input: TokenStream) -> TokenStream {
    template::CodeGenerator::expand_template_function(input.into()).into()
}
