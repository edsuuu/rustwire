//! Procedural macros of `rust-wire`. Use them through that crate.

use proc_macro::TokenStream;

mod actions;
mod component;
mod template;

/// `#[derive(Component)]`.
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
