use proc_macro2::TokenStream;
use quote::quote;

pub(crate) fn expand(_input: TokenStream) -> TokenStream {
    quote!(compile_error!("template! is not implemented yet");)
}
