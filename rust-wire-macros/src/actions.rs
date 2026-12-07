use proc_macro2::TokenStream;
use quote::quote;

pub(crate) fn expand(_attribute: TokenStream, _item: TokenStream) -> TokenStream {
    quote!(compile_error!("#[actions] is not implemented yet");)
}
