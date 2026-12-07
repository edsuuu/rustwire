//! The `.rw` compiler: template text to Rust statements that write into `__out` (and read `__cx`).

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;
use syn::parse::{ParseStream, Parser};
use syn::{Expr, Ident, LitStr, Path, Signature, Token, Visibility};

pub(crate) struct Compiled {
    pub code: TokenStream,
    /// The component types named by `@rw`, without duplicates.
    pub children: Vec<Path>,
}

#[derive(PartialEq)]
enum Kind {
    Root,
    If { elsed: bool },
    Foreach,
    Error,
}

/// An open block. `done` holds the finished branches of an `@if` chain.
struct Frame {
    kind: Kind,
    line: usize,
    done: TokenStream,
    head: TokenStream,
    body: TokenStream,
}

impl Frame {
    fn new(kind: Kind, line: usize, head: TokenStream) -> Self {
        Self { kind, line, head, done: TokenStream::new(), body: TokenStream::new() }
    }

    /// `@else`/`@elseif`: files the current branch and starts the one headed by `head`.
    fn branch(&mut self, head: TokenStream) {
        let (old, body) = (std::mem::replace(&mut self.head, head), std::mem::take(&mut self.body));
        self.done.extend(quote!(#old { #body } else));
    }

    fn close(self) -> TokenStream {
        let Self { done, head, body, .. } = self;
        quote!(#done #head { #body })
    }
}

fn flush(literal: &mut String, body: &mut TokenStream) {
    if !literal.is_empty() {
        body.extend(quote!(__out.push_str(#literal);));
        literal.clear();
    }
}

/// `component` is false for `template!`, which has neither errors nor children.
pub(crate) fn compile(source: &str, file: &str, component: bool) -> Result<Compiled, String> {
    let mut stack = vec![Frame::new(Kind::Root, 1, TokenStream::new())];
    let mut children: Vec<Path> = Vec::new();
    let mut nested = 0;
    let mut literal = String::new();
    let mut rest = source;

    while let Some(at) = rest.find(['@', '{']) {
        literal.push_str(&rest[..at]);
        rest = &rest[at..];
        let line = 1 + source[..source.len() - rest.len()].matches('\n').count();
        let fail = |message: String| format!("{file}:{line}: {message}");
        let tokens = |text: &str| match text.parse::<TokenStream>() {
            Ok(tokens) if !tokens.is_empty() => Ok(tokens),
            _ => Err(fail(format!("invalid Rust expression `{}`", text.trim()))),
        };

        if let Some(after) = rest.strip_prefix("{{--") {
            let end = after.find("--}}").ok_or_else(|| fail("unclosed `{{--`".into()))?;
            rest = &after[end + 4..];
            continue;
        }
        // ponytail: an expression containing "}}" ends early, move it to a method.
        let echo = [("{!!", "!!}", quote!(raw)), ("{{", "}}", quote!(text))]
            .into_iter()
            .find_map(|(open, close, function)| Some((open, rest.strip_prefix(open)?, close, function)));
        if let Some((open, after, close, function)) = echo {
            let end = after.find(close).ok_or_else(|| fail(format!("unclosed `{open}`")))?;
            let value = tokens(&after[..end])?;
            let body = &mut stack.last_mut().expect("root").body;
            flush(&mut literal, body);
            body.extend(quote!(::rust_wire::__private::#function(__out, &(#value));));
            rest = &after[end + close.len()..];
            continue;
        }
        if let Some(after) = rest.strip_prefix("@@") {
            literal.push('@');
            rest = after;
            continue;
        }

        let after = &rest[1..];
        let word = &after[..after.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(after.len())];
        let after = &after[word.len()..];
        let takes_args = matches!(word, "if" | "elseif" | "foreach" | "error" | "rw");
        let bare = matches!(word, "else" | "endif" | "endforeach" | "enderror");
        if !rest.starts_with('@') || !(bare || takes_args && after.starts_with('(')) {
            literal.push_str(&rest[..1]);
            rest = &rest[1..];
            continue;
        }
        let args = if takes_args {
            let end = closing_paren(after).ok_or_else(|| fail(format!("unclosed `@{word}(`")))?;
            rest = &after[end + 1..];
            tokens(&after[1..end])?
        } else {
            rest = after;
            TokenStream::new()
        };
        if !component && matches!(word, "rw" | "error" | "enderror") {
            return Err(fail(format!("`@{word}` only works in a component view")));
        }

        let in_loop = stack.iter().any(|frame| frame.kind == Kind::Foreach);
        let top = stack.last_mut().expect("root");
        flush(&mut literal, &mut top.body);
        let stray = || fail(format!("unexpected `@{word}`"));
        match word {
            "if" => stack.push(Frame::new(Kind::If { elsed: false }, line, quote!(if #args))),
            "elseif" | "else" => {
                if top.kind != (Kind::If { elsed: false }) {
                    return Err(stray());
                }
                if word == "else" {
                    top.kind = Kind::If { elsed: true };
                    top.branch(TokenStream::new());
                } else {
                    top.branch(quote!(if #args));
                }
            }
            "foreach" => stack.push(Frame::new(Kind::Foreach, line, quote!(for #args))),
            "error" => {
                // Owned, so the body can still borrow `__cx` mutably for `@rw`.
                let head = quote!(if let ::core::option::Option::Some(__message) =
                    __cx.error(#args).map(::std::string::String::from));
                let mut frame = Frame::new(Kind::Error, line, head);
                frame.body = quote!(let message: &str = &__message;);
                stack.push(frame);
            }
            "endif" | "endforeach" | "enderror" => {
                let matches = match word {
                    "endif" => matches!(top.kind, Kind::If { .. }),
                    "endforeach" => top.kind == Kind::Foreach,
                    _ => top.kind == Kind::Error,
                };
                if !matches {
                    return Err(stray());
                }
                let block = stack.pop().expect("not root").close();
                stack.last_mut().expect("root").body.extend(block);
            }
            _ => {
                let (path, key, params) = child_args.parse2(args).map_err(|error| fail(format!("`@rw`: {error}")))?;
                let key = match key {
                    Some(key) => quote!((#key).to_string()),
                    None if in_loop => return Err(fail("`@rw` inside `@foreach` needs `key = ..`".into())),
                    None => {
                        // Prefixed so a position never collides with a user's numeric key.
                        let position = format!("rw-{nested}");
                        quote!(::std::string::String::from(#position))
                    }
                };
                nested += 1;
                let names = params.iter().map(|(name, _)| name);
                let values = params.iter().map(|(_, value)| value);
                top.body.extend(quote! {
                    __cx.child::<#path>(__out, #key, ::rust_wire::__private::serde_json::json!({ #(#names: (#values)),* }))
                        .await?;
                });
                if !children.iter().any(|seen| quote!(#seen).to_string() == quote!(#path).to_string()) {
                    children.push(path);
                }
            }
        }
    }

    let mut root = stack.pop().expect("root");
    if root.kind != Kind::Root {
        let name = match root.kind {
            Kind::If { .. } => "if",
            Kind::Foreach => "foreach",
            _ => "error",
        };
        return Err(format!("{file}:{}: `@{name}` is never closed", root.line));
    }
    literal.push_str(rest);
    flush(&mut literal, &mut root.body);
    Ok(Compiled { code: root.body, children })
}

type ChildArgs = (Path, Option<Expr>, Vec<(String, Expr)>);

/// `Type, key = expr, name = expr, ..`
fn child_args(input: ParseStream) -> syn::Result<ChildArgs> {
    let path = input.parse()?;
    let (mut key, mut params) = (None, Vec::new());
    while !input.is_empty() {
        input.parse::<Token![,]>()?;
        if input.is_empty() {
            break;
        }
        let name = Ident::parse_any(input)?.unraw().to_string();
        input.parse::<Token![=]>()?;
        let value = input.parse()?;
        if name == "key" {
            key = Some(value);
        } else {
            params.push((name, value));
        }
    }
    Ok((path, key, params))
}

/// The index of the `)` matching the `(` that starts `text`.
// ponytail: no raw strings or lifetimes inside directive arguments, parse with syn if they are ever needed.
fn closing_paren(text: &str) -> Option<usize> {
    let mut depth = 0;
    let mut chars = text.char_indices();
    while let Some((index, c)) = chars.next() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            '"' | '\'' => loop {
                match chars.next()?.1 {
                    '\\' => {
                        chars.next()?;
                    }
                    end if end == c => break,
                    _ => {}
                }
            },
            _ => {}
        }
    }
    None
}

/// Compiles the file at `path` (relative to the crate root). The code also `include_str!`s it, so
/// that editing the view rebuilds.
pub(crate) fn compile_file(path: &str, component: bool) -> Result<Compiled, String> {
    let root = std::env::var("CARGO_MANIFEST_DIR").map_err(|error| format!("CARGO_MANIFEST_DIR: {error}"))?;
    let full = std::path::Path::new(&root).join(path);
    let source = std::fs::read_to_string(&full).map_err(|error| format!("{}: {error}", full.display()))?;
    let mut compiled = compile(&source, path, component)?;
    let full = full.to_str().ok_or_else(|| format!("{path}: the path is not UTF-8"))?;
    let code = compiled.code;
    compiled.code = quote!(const _: &str = include_str!(#full); #code);
    Ok(compiled)
}

pub(crate) fn expand(input: TokenStream) -> TokenStream {
    let parser = |input: ParseStream| {
        let visibility: Visibility = input.parse()?;
        let signature: Signature = input.parse()?;
        input.parse::<Token![,]>()?;
        let path: LitStr = input.parse()?;
        input.parse::<Option<Token![,]>>()?;
        let code = compile_file(&path.value(), false).map_err(|error| syn::Error::new(path.span(), error))?.code;
        Ok(quote! {
            #[allow(unused, clippy::all)]
            #visibility #signature -> ::std::string::String {
                let mut __buffer = ::std::string::String::new();
                let __out = &mut __buffer;
                #code
                __buffer
            }
        })
    };
    parser.parse2(input).unwrap_or_else(syn::Error::into_compile_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(source: &str) -> String {
        compile(source, "v.rw", true).unwrap_or_else(|error| panic!("{error}")).code.to_string()
    }

    fn error(source: &str) -> String {
        compile(source, "v.rw", true).err().expect("should not compile")
    }

    fn expected(tokens: TokenStream) -> String {
        tokens.to_string()
    }

    #[test]
    fn echoes_and_comments() {
        assert_eq!(
            code("a{{ self.x }}{!! y !!}{{-- no @if( --}}b{c"),
            expected(quote! {
                __out.push_str("a");
                ::rust_wire::__private::text(__out, &(self.x));
                ::rust_wire::__private::raw(__out, &(y));
                __out.push_str("b{c");
            })
        );
    }

    #[test]
    fn blocks() {
        assert_eq!(
            code("@if(a == \")\")1@elseif(b(')'))2@else 3@endif@foreach(x in y)@@@endforeach"),
            expected(quote! {
                if a == ")" { __out.push_str("1"); }
                else if b(')') { __out.push_str("2"); }
                else { __out.push_str(" 3"); }
                for x in y { __out.push_str("@"); }
            })
        );
        let error = code("@error(\"name\"){{ message }}@enderror");
        assert!(error.contains("__cx . error (\"name\")"), "{error}");
        assert!(error.contains("let message : & str = & __message ;"), "{error}");
    }

    #[test]
    fn other_at_signs_are_text() {
        let text = "a@b.com @media @iffy( @if (x) @elsewhere @rw @";
        assert_eq!(code(text), expected(quote!(__out.push_str(#text);)));
        let text = "@@if(x)";
        assert_eq!(code(text), expected(quote!(__out.push_str("@if(x)");)));
    }

    #[test]
    fn children() {
        let compiled =
            compile("@rw(Form)@foreach(i in x)@rw(a::Row, key = i, n = i + 1)@endforeach@rw(Form)", "v", true)
                .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(compiled.children.len(), 2);
        let code = compiled.code.to_string();
        assert!(code.contains("\"rw-0\"") && code.contains("\"rw-2\""), "{code}");
        assert!(code.contains("(i) . to_string ()") && code.contains("\"n\" : (i + 1)"), "{code}");
    }

    #[test]
    fn errors_name_the_file_and_line() {
        for (source, line, message) in [
            ("\n@if(x)", 2, "never closed"),
            ("@foreach(a in b)\n@endif", 2, "unexpected `@endif`"),
            ("@else", 1, "unexpected"),
            ("@if(a)@else\n@elseif(b)@endif", 2, "unexpected `@elseif`"),
            ("@if(a)@error(\"x\")@endif@enderror", 1, "unexpected `@endif`"),
            ("\n\n{{ x", 3, "unclosed `{{`"),
            ("@if(x", 1, "unclosed `@if(`"),
            ("{{ }}", 1, "invalid Rust"),
            ("@foreach(a in b)\n@if(c)@rw(Row)@endif@endforeach", 2, "needs `key"),
        ] {
            let error = error(source);
            assert!(error.starts_with(&format!("v.rw:{line}: ")) && error.contains(message), "{source:?}: {error}");
        }
        for source in ["@rw(A)", "@error(\"x\")@enderror"] {
            assert!(compile(source, "v", false).is_err());
        }
    }
}
