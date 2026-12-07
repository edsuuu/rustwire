use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;
use syn::{Attribute, Data, DeriveInput, Error, Expr, Fields, LitStr, Meta, Path, Result, Token};

use crate::template;

pub(crate) fn derive(input: TokenStream) -> TokenStream {
    syn::parse2(input).and_then(generate).unwrap_or_else(Error::into_compile_error)
}

fn generate(input: DeriveInput) -> Result<TokenStream> {
    let ident = &input.ident;
    let fields = match &input.data {
        Data::Struct(data) if input.generics.params.is_empty() => match &data.fields {
            Fields::Named(fields) => Some(&fields.named),
            _ => None,
        },
        _ => None,
    }
    .ok_or_else(|| Error::new_spanned(ident, "`Component` needs a struct with named fields and no generics"))?;

    let (mut name, mut view, mut inline, mut title, mut layout) = (None, None, None, None, None::<Path>);
    for attr in input.attrs.iter().filter(|attr| attr.path().is_ident("rw")) {
        attr.parse_nested_meta(|meta| {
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

    reject_renames(&input.attrs)?;
    let (mut locked, mut url) = (Vec::new(), Vec::new());
    for field in fields {
        reject_renames(&field.attrs)?;
        let prop = field.ident.as_ref().expect("named field").unraw().to_string();
        for attr in &field.attrs {
            if attr.path().is_ident("rw") {
                return Err(Error::new_spanned(attr, "`#[rw(..)]` belongs on the struct, not on a field"));
            } else if attr.path().is_ident("locked") {
                attr.meta.require_path_only()?;
                locked.push(prop.clone());
            } else if attr.path().is_ident("url") {
                let mut key = prop.clone();
                if !matches!(attr.meta, Meta::Path(_)) {
                    attr.parse_nested_meta(|meta| {
                        if !meta.path.is_ident("alias") {
                            return Err(meta.error("unknown key: expected `alias`"));
                        }
                        key = meta.value()?.parse::<LitStr>()?.value();
                        Ok(())
                    })?;
                }
                url.push(quote!((#prop, #key)));
            }
        }
    }

    let name = name.unwrap_or_else(|| kebab(&ident.unraw().to_string()));
    let compiled = match (view, inline) {
        (Some(_), Some(_)) => Err("use either `view` or `inline`".to_owned()),
        (None, Some(source)) => template::compile(&source, "inline template", true),
        (view, None) => template::compile_file(&view.unwrap_or_else(|| format!("views/{name}.rw")), true),
    }
    .map_err(|error| Error::new_spanned(ident, error))?;
    let (code, children) = (compiled.code, compiled.children);

    let title = title.map(|title| quote!(const TITLE: &'static str = #title;));
    let layout = layout.map(|layout| {
        quote! {
            fn layout(__title: &str, __body: &str) -> ::std::string::String {
                #layout(__title, __body)
            }
        }
    });

    Ok(quote! {
        #[automatically_derived]
        #[allow(unused, clippy::all)]
        impl ::rust_wire::Component for #ident {
            const NAME: &'static str = #name;
            #title
            const LOCKED: &'static [&'static str] = &[#(#locked),*];
            const URL: &'static [(&'static str, &'static str)] = &[#(#url),*];
            #layout

            async fn render(&self, __cx: &mut ::rust_wire::Render, __out: &mut ::std::string::String)
                -> ::rust_wire::Result
            {
                #code
                ::core::result::Result::Ok(())
            }

            fn find(name: &str, depth: u8) -> ::core::option::Option<::rust_wire::UpdateFn> {
                if depth == 0 {
                    ::core::option::Option::None
                } else if name == <Self as ::rust_wire::Component>::NAME {
                    ::core::option::Option::Some(::rust_wire::engine::update_boxed::<Self>)
                } else {
                    ::core::option::Option::None
                        #(.or_else(|| <#children as ::rust_wire::Component>::find(name, depth - 1)))*
                }
            }
        }
    })
}

/// `#[locked]` and `#[url]` match the field's Rust name, so a serde rename would silently unlock it.
fn reject_renames(attrs: &[Attribute]) -> Result<()> {
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("serde")) {
        attr.parse_nested_meta(|meta| {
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

fn kebab(ident: &str) -> String {
    let mut out = String::new();
    for (index, letter) in ident.chars().enumerate() {
        if letter.is_uppercase() && index > 0 {
            out.push('-');
        }
        out.extend(letter.to_lowercase());
    }
    out
}
