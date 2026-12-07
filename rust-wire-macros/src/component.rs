use proc_macro2::TokenStream;
use quote::quote;

pub(crate) fn derive(_input: TokenStream) -> TokenStream {
    quote!(compile_error!("derive(Component) is not implemented yet");)
}
