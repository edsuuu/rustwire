use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;
use syn::{Attribute, Data, DeriveInput, Error, Expr, Fields, LitStr, Meta, Path, Result, Token};

use crate::template::CodeGenerator;

/// `derive(Component)`.
pub(crate) struct ComponentDerive;

impl ComponentDerive {
    pub(crate) fn derive_component(input: TokenStream) -> TokenStream {
        syn::parse2(input).and_then(Self::generate_implementation).unwrap_or_else(Error::into_compile_error)
    }

    fn generate_implementation(input: DeriveInput) -> Result<TokenStream> {
        let identifier = &input.ident;
        let fields = match &input.data {
            Data::Struct(data) if input.generics.params.is_empty() => match &data.fields {
                Fields::Named(fields) => Some(&fields.named),
                _ => None,
            },
            _ => None,
        }
        .ok_or_else(|| {
            Error::new_spanned(identifier, "`Component` needs a struct with named fields and no generics")
        })?;

        let (mut name, mut view, mut inline, mut title, mut layout) = (None, None, None, None, None::<Path>);
        for attribute in input.attrs.iter().filter(|attribute| attribute.path().is_ident("rw")) {
            attribute.parse_nested_meta(|meta| {
                let slot = if meta.path.is_ident("name") {
                    &mut name
                } else if meta.path.is_ident("view") {
                    &mut view
                } else if meta.path.is_ident("inline") {
                    &mut inline
                } else if meta.path.is_ident("title") {
                    &mut title
                } else if meta.path.is_ident("layout") {
                    layout = Some(meta.value()?.parse()?);
                    return Ok(());
                } else {
                    return Err(meta.error("unknown key: expected `view`, `inline`, `name`, `title` or `layout`"));
                };
                *slot = Some(meta.value()?.parse::<LitStr>()?.value());
                Ok(())
            })?;
        }

        Self::reject_renames(&input.attrs)?;
        let (mut locked, mut url) = (Vec::new(), Vec::new());
        for field in fields {
            Self::reject_renames(&field.attrs)?;
            let property = field.ident.as_ref().expect("named field").unraw().to_string();
            for attribute in &field.attrs {
                if attribute.path().is_ident("rw") {
                    return Err(Error::new_spanned(attribute, "`#[rw(..)]` belongs on the struct, not on a field"));
                } else if attribute.path().is_ident("locked") {
                    attribute.meta.require_path_only()?;
                    locked.push(property.clone());
                } else if attribute.path().is_ident("url") {
                    let mut key = property.clone();
                    if !matches!(attribute.meta, Meta::Path(_)) {
                        attribute.parse_nested_meta(|meta| {
                            if !meta.path.is_ident("alias") {
                                return Err(meta.error("unknown key: expected `alias`"));
                            }
                            key = meta.value()?.parse::<LitStr>()?.value();
                            Ok(())
                        })?;
                    }
                    url.push(quote!((#property, #key)));
                }
            }
        }

        let name = name.unwrap_or_else(|| Self::convert_to_kebab_case(&identifier.unraw().to_string()));
        let compiled = match (view, inline) {
            (Some(_), Some(_)) => Err("use either `view` or `inline`".to_owned()),
            (None, Some(source)) => CodeGenerator::compile_source(&source, "inline template", true),
            (view, None) => CodeGenerator::compile_file(&view.unwrap_or_else(|| format!("views/{name}.rw")), true),
        }
        .map_err(|error| Error::new_spanned(identifier, error))?;
        let (code, children) = (compiled.code, compiled.children);

        let title = title.map(|title| quote!(const TITLE: &'static str = #title;));
        let layout = layout.map(|layout| {
            quote! {
                fn wrap_in_layout(__title: &str, __body: &str) -> ::std::string::String {
                    #layout(__title, __body)
                }
            }
        });

        Ok(quote! {
            #[automatically_derived]
            #[allow(unused, clippy::all)]
            impl ::rust_wire::Component for #identifier {
                const NAME: &'static str = #name;
                #title
                const LOCKED: &'static [&'static str] = &[#(#locked),*];
                const URL: &'static [(&'static str, &'static str)] = &[#(#url),*];
                #layout

                async fn render(&self, __renderer: &mut ::rust_wire::ViewRenderer, __output: &mut ::std::string::String)
                    -> ::rust_wire::Result
                {
                    #code
                    ::core::result::Result::Ok(())
                }

                fn find_update_handler(name: &str, depth: u8) -> ::core::option::Option<::rust_wire::UpdateHandler> {
                    if depth == 0 {
                        ::core::option::Option::None
                    } else if name == <Self as ::rust_wire::Component>::NAME {
                        ::core::option::Option::Some(::rust_wire::UpdateProcessor::run_boxed_update::<Self>)
                    } else {
                        ::core::option::Option::None
                            #(.or_else(|| <#children as ::rust_wire::Component>::find_update_handler(name, depth - 1)))*
                    }
                }
            }
        })
    }

    /// `#[locked]` and `#[url]` match the field's Rust name, so a serde rename would silently unlock it.
    fn reject_renames(attributes: &[Attribute]) -> Result<()> {
        for attribute in attributes.iter().filter(|attribute| attribute.path().is_ident("serde")) {
            attribute.parse_nested_meta(|meta| {
                if ["rename", "rename_all", "flatten"].iter().any(|key| meta.path.is_ident(key)) {
                    return Err(meta.error("a component's fields must serialize under their own names"));
                }
                // Skip the value of any other key, such as `default = "path"` or `bound(..)`.
                if meta.input.peek(Token![=]) {
                    meta.value()?.parse::<Expr>()?;
                } else if meta.input.peek(syn::token::Paren) {
                    meta.input.parse::<proc_macro2::Group>()?;
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    fn convert_to_kebab_case(identifier: &str) -> String {
        let mut output = String::new();
        for (index, letter) in identifier.chars().enumerate() {
            if letter.is_uppercase() && index > 0 {
                output.push('-');
            }
            output.extend(letter.to_lowercase());
        }
        output
    }
}
