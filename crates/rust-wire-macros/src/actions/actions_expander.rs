use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::ext::IdentExt;
use syn::{Attribute, Error, FnArg, ImplItem, ImplItemFn, ItemImpl, LitStr, Pat, Result, ReturnType, Type, Visibility};

/// `#[rust_wire::actions]`.
pub(crate) struct ActionsExpander;

impl ActionsExpander {
    pub(crate) fn expand_actions(attribute: TokenStream, item: TokenStream) -> TokenStream {
        let mut item: ItemImpl = match syn::parse2(item) {
            Ok(item) => item,
            Err(error) => return error.into_compile_error(),
        };
        let generated = Self::generate_implementation(&attribute, &item);
        for member in &mut item.items {
            if let ImplItem::Fn(method) = member {
                method.attrs.retain(|attribute| !attribute.path().is_ident("on"));
            }
        }
        let generated = generated.unwrap_or_else(|error| {
            // The empty impl keeps a "no actions block" error from burying the real one.
            let error = error.into_compile_error();
            let self_type = &item.self_ty;
            quote!(#error impl ::rust_wire::Actions for #self_type {})
        });
        quote!(#item #generated)
    }

    fn generate_implementation(attribute: &TokenStream, item: &ItemImpl) -> Result<TokenStream> {
        let self_type = &item.self_ty;
        let plain = matches!(&**self_type, Type::Path(path)
            if path.path.segments.last().is_some_and(|segment| segment.arguments.is_none()));
        if !attribute.is_empty() || item.trait_.is_some() || !item.generics.params.is_empty() || !plain {
            return Err(Error::new_spanned(
                self_type,
                "`#[rust_wire::actions]` takes no arguments and goes on an inherent `impl Type` block without generics",
            ));
        }

        let (mut mount, mut updated) = (None, None);
        let (mut updated_fields, mut actions, mut listeners) = (Vec::new(), Vec::new(), Vec::new());

        for member in &item.items {
            let ImplItem::Fn(method) = member else { continue };
            let name = method.sig.ident.unraw().to_string();
            // A method compiled out by `#[cfg]` must take its generated code with it.
            let conditions: Vec<&Attribute> =
                method.attrs.iter().filter(|attribute| attribute.path().is_ident("cfg")).collect();
            let events = method
                .attrs
                .iter()
                .filter(|attribute| attribute.path().is_ident("on"))
                .map(|attribute| attribute.parse_args::<LitStr>())
                .collect::<Result<Vec<_>>>()?;
            let has_self = method.sig.receiver().is_some();
            let is_hook = name == "mount" || name == "updated" || name.starts_with("updated_");
            let is_action = has_self && !is_hook && matches!(method.vis, Visibility::Public(_));

            if !is_action && !events.is_empty() {
                let message = "`#[on]` needs a `pub` action method that takes `self`";
                return Err(Error::new_spanned(&method.sig.ident, message));
            }

            if is_action {
                let (statements, parameters) = Self::read_arguments(method)?;
                let call = Self::build_invocation(method, &parameters);
                actions
                    .push(quote!(#(#conditions)* #name => { #(#statements)* #call ::core::result::Result::Ok(true) }));
                listeners.extend(events.iter().map(|event| quote!(#(#conditions)* (#event, #name))));
            } else if !has_self || !is_hook {
                continue;
            } else if name == "mount" {
                let (statements, parameters) = Self::read_arguments(method)?;
                let call = Self::build_invocation(method, &parameters);
                mount = Some(quote! {
                    #(#conditions)*
                    async fn mount_component(
                        &mut self,
                        context: &mut ::rust_wire::ComponentContext,
                        mut arguments: ::rust_wire::ActionArguments,
                    ) -> ::rust_wire::Result {
                        #(#statements)*
                        #call
                        ::core::result::Result::Ok(())
                    }
                });
            } else if name == "updated" {
                let parameters = Self::read_hook_parameters(method, Some(quote!(path)))?;
                let call = Self::build_invocation(method, &parameters);
                updated = Some(quote!(#(#conditions)* { #call }));
            } else {
                let call = Self::build_invocation(method, &Self::read_hook_parameters(method, None)?);
                let field = &name["updated_".len()..];
                updated_fields.push(quote!(#(#conditions)* #field => { #call }));
            }
        }

        let updated = (updated.is_some() || !updated_fields.is_empty()).then(|| {
            quote! {
                async fn run_updated_hooks(
                    &mut self,
                    context: &mut ::rust_wire::ComponentContext,
                    path: &str,
                ) -> ::rust_wire::Result {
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
                async fn call_action(
                    &mut self,
                    context: &mut ::rust_wire::ComponentContext,
                    method: &str,
                    mut arguments: ::rust_wire::ActionArguments,
                ) -> ::rust_wire::Result<bool> {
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
            impl ::rust_wire::Actions for #self_type {
                const LISTENERS: &'static [(&'static str, &'static str)] = &[#(#listeners),*];
                #mount
                #updated
                #call
            }
        })
    }

    /// The statement running `self.method(parameters)`: awaited if `async`, with `?` if it returns
    /// anything, which must then be a `Result<(), _>`.
    fn build_invocation(method: &ImplItemFn, parameters: &[TokenStream]) -> TokenStream {
        let identifier = &method.sig.ident;
        let wait = method.sig.asyncness.map(|_| quote!(.await));
        let unit = match &method.sig.output {
            ReturnType::Default => true,
            ReturnType::Type(_, output) => matches!(&**output, Type::Tuple(tuple) if tuple.elems.is_empty()),
        };
        let question = (!unit).then(|| quote!(?));
        quote!(let () = self.#identifier(#(#parameters),*) #wait #question;)
    }

    /// The parameters after `self`.
    fn list_parameters(method: &ImplItemFn) -> impl Iterator<Item = (&Pat, &Type)> {
        method.sig.inputs.iter().filter_map(|input| match input {
            FnArg::Typed(input) => Some((&*input.pat, &*input.ty)),
            FnArg::Receiver(_) => None,
        })
    }

    fn is_component_context(parameter_type: &Type) -> bool {
        matches!(parameter_type, Type::Reference(reference) if reference.mutability.is_some()
            && matches!(&*reference.elem, Type::Path(path)
                if path.path.segments.last().is_some_and(|segment| segment.ident == "ComponentContext")))
    }

    /// For `mount` and actions: the `let`s that read `arguments`, and the expressions to pass.
    fn read_arguments(method: &ImplItemFn) -> Result<(Vec<TokenStream>, Vec<TokenStream>)> {
        let (mut statements, mut parameters) = (Vec::new(), Vec::new());
        for (pattern, parameter_type) in Self::list_parameters(method) {
            if Self::is_component_context(parameter_type) {
                parameters.push(quote!(context));
                continue;
            }
            let Pat::Ident(pattern) = pattern else {
                return Err(Error::new_spanned(pattern, "parameters must be plain identifiers, such as `id: i64`"));
            };
            // Not the user's own name: a parameter called `arguments` or `context` must not shadow ours.
            let local = format_ident!("__argument{}", statements.len());
            let name = pattern.ident.unraw().to_string();
            statements.push(quote!(let #local = arguments.take_argument::<#parameter_type>(#name)?;));
            parameters.push(quote!(#local));
        }
        Ok((statements, parameters))
    }

    /// For the `updated` hooks: the context, plus at most one other parameter when `extra` is given.
    fn read_hook_parameters(method: &ImplItemFn, mut extra: Option<TokenStream>) -> Result<Vec<TokenStream>> {
        Self::list_parameters(method)
            .map(|(pattern, parameter_type)| {
                if Self::is_component_context(parameter_type) {
                    return Ok(quote!(context));
                }
                extra.take().ok_or_else(|| {
                    let message = "this hook only takes `&mut ComponentContext` (and `updated` also the field path)";
                    Error::new_spanned(pattern, message)
                })
            })
            .collect()
    }
}
