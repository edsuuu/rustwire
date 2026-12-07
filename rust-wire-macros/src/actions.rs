use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::ext::IdentExt;
use syn::{Attribute, Error, FnArg, ImplItem, ImplItemFn, ItemImpl, LitStr, Pat, Result, ReturnType, Type, Visibility};

pub(crate) fn expand(attribute: TokenStream, item: TokenStream) -> TokenStream {
    let mut item: ItemImpl = match syn::parse2(item) {
        Ok(item) => item,
        Err(error) => return error.into_compile_error(),
    };
    let generated = generate(&attribute, &item);
    for member in &mut item.items {
        if let ImplItem::Fn(method) = member {
            method.attrs.retain(|attr| !attr.path().is_ident("on"));
        }
    }
    let generated = generated.unwrap_or_else(|error| {
        // The empty impl keeps a "no actions block" error from burying the real one.
        let error = error.into_compile_error();
        let ty = &item.self_ty;
        quote!(#error impl ::rust_wire::Actions for #ty {})
    });
    quote!(#item #generated)
}

fn generate(attribute: &TokenStream, item: &ItemImpl) -> Result<TokenStream> {
    let ty = &item.self_ty;
    let plain = matches!(&**ty, Type::Path(path) if path.path.segments.last().is_some_and(|s| s.arguments.is_none()));
    if !attribute.is_empty() || item.trait_.is_some() || !item.generics.params.is_empty() || !plain {
        return Err(Error::new_spanned(
            ty,
            "`#[rust_wire::actions]` takes no arguments and goes on an inherent `impl Type` block without generics",
        ));
    }

    let (mut mount, mut updated) = (None, None);
    let (mut updated_fields, mut actions, mut listeners) = (Vec::new(), Vec::new(), Vec::new());

    for member in &item.items {
        let ImplItem::Fn(method) = member else { continue };
        let name = method.sig.ident.unraw().to_string();
        // A method compiled out by `#[cfg]` must take its generated code with it.
        let cfg: Vec<&Attribute> = method.attrs.iter().filter(|attr| attr.path().is_ident("cfg")).collect();
        let events = method
            .attrs
            .iter()
            .filter(|attr| attr.path().is_ident("on"))
            .map(|attr| attr.parse_args::<LitStr>())
            .collect::<Result<Vec<_>>>()?;
        let has_self = method.sig.receiver().is_some();
        let is_hook = name == "mount" || name == "updated" || name.starts_with("updated_");
        let is_action = has_self && !is_hook && matches!(method.vis, Visibility::Public(_));

        if !is_action && !events.is_empty() {
            return Err(Error::new_spanned(&method.sig.ident, "`#[on]` needs a `pub` action method that takes `self`"));
        }

        if is_action {
            let (lets, params) = take_args(method)?;
            let call = invoke(method, &params);
            actions.push(quote!(#(#cfg)* #name => { #(#lets)* #call ::core::result::Result::Ok(true) }));
            listeners.extend(events.iter().map(|event| quote!(#(#cfg)* (#event, #name))));
        } else if !has_self || !is_hook {
            continue;
        } else if name == "mount" {
            let (lets, params) = take_args(method)?;
            let call = invoke(method, &params);
            mount = Some(quote! {
                #(#cfg)*
                async fn mount(&mut self, cx: &mut ::rust_wire::Ctx, mut args: ::rust_wire::Args) -> ::rust_wire::Result {
                    #(#lets)*
                    #call
                    ::core::result::Result::Ok(())
                }
            });
        } else if name == "updated" {
            let call = invoke(method, &hook_args(method, Some(quote!(path)))?);
            updated = Some(quote!(#(#cfg)* { #call }));
        } else {
            let call = invoke(method, &hook_args(method, None)?);
            let field = &name["updated_".len()..];
            updated_fields.push(quote!(#(#cfg)* #field => { #call }));
        }
    }

    let updated = (updated.is_some() || !updated_fields.is_empty()).then(|| {
        quote! {
            async fn updated(&mut self, cx: &mut ::rust_wire::Ctx, path: &str) -> ::rust_wire::Result {
                #updated
                match path.split('.').next().unwrap_or(path) {
                    #(#updated_fields)*
                    _ => {}
                }
                ::core::result::Result::Ok(())
            }
        }
    });
    let call = (!actions.is_empty()).then(|| {
        quote! {
            async fn call(&mut self, cx: &mut ::rust_wire::Ctx, method: &str, mut args: ::rust_wire::Args)
                -> ::rust_wire::Result<bool>
            {
                match method {
                    #(#actions)*
                    _ => ::core::result::Result::Ok(false),
                }
            }
        }
    });

    Ok(quote! {
        #[automatically_derived]
        #[allow(unused, clippy::all)]
        impl ::rust_wire::Actions for #ty {
            const LISTENERS: &'static [(&'static str, &'static str)] = &[#(#listeners),*];
            #mount
            #updated
            #call
        }
    })
}

/// The statement running `self.method(params)`: awaited if `async`, with `?` if it returns anything,
/// which must then be a `Result<(), _>`.
fn invoke(method: &ImplItemFn, params: &[TokenStream]) -> TokenStream {
    let ident = &method.sig.ident;
    let wait = method.sig.asyncness.map(|_| quote!(.await));
    let unit = match &method.sig.output {
        ReturnType::Default => true,
        ReturnType::Type(_, ty) => matches!(&**ty, Type::Tuple(tuple) if tuple.elems.is_empty()),
    };
    let question = (!unit).then(|| quote!(?));
    quote!(let () = self.#ident(#(#params),*) #wait #question;)
}

/// The parameters after `self`.
fn inputs(method: &ImplItemFn) -> impl Iterator<Item = (&Pat, &Type)> {
    method.sig.inputs.iter().filter_map(|input| match input {
        FnArg::Typed(input) => Some((&*input.pat, &*input.ty)),
        FnArg::Receiver(_) => None,
    })
}

fn is_ctx(ty: &Type) -> bool {
    matches!(ty, Type::Reference(reference) if reference.mutability.is_some()
        && matches!(&*reference.elem, Type::Path(path) if path.path.segments.last().is_some_and(|s| s.ident == "Ctx")))
}

/// For `mount` and actions: the `let`s that read `args`, and the expressions to pass.
fn take_args(method: &ImplItemFn) -> Result<(Vec<TokenStream>, Vec<TokenStream>)> {
    let (mut lets, mut params) = (Vec::new(), Vec::new());
    for (pat, ty) in inputs(method) {
        if is_ctx(ty) {
            params.push(quote!(cx));
            continue;
        }
        let Pat::Ident(pat) = pat else {
            return Err(Error::new_spanned(pat, "parameters must be plain identifiers, such as `id: i64`"));
        };
        // Not the user's own name: a parameter called `args` or `cx` must not shadow ours.
        let local = format_ident!("__arg{}", lets.len());
        let name = pat.ident.unraw().to_string();
        lets.push(quote!(let #local = args.take::<#ty>(#name)?;));
        params.push(quote!(#local));
    }
    Ok((lets, params))
}

/// For the `updated` hooks: `Ctx`, plus at most one other parameter when `extra` is given.
fn hook_args(method: &ImplItemFn, mut extra: Option<TokenStream>) -> Result<Vec<TokenStream>> {
    inputs(method)
        .map(|(pat, ty)| {
            if is_ctx(ty) {
                return Ok(quote!(cx));
            }
            extra.take().ok_or_else(|| {
                Error::new_spanned(pat, "this hook only takes `&mut Ctx` (and `updated` also the field path)")
            })
        })
        .collect()
}
