//! The `.rw` compiler: template segments to Rust statements that write into `__output` (and read
//! `__renderer`).

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;
use syn::parse::{ParseStream, Parser};
use syn::{Expr, Ident, LitStr, Path, Signature, Token, Visibility};

use super::template_parser::{Segment, TemplateParser};

pub(crate) struct Compiled {
    pub code: TokenStream,
    /// The component types named by `@rw`, without duplicates.
    pub children: Vec<Path>,
}

#[derive(PartialEq)]
enum BlockKind {
    Root,
    If { has_else: bool },
    Foreach,
    Error,
}

/// An open block. `done` holds the finished branches of an `@if` chain.
struct Block {
    kind: BlockKind,
    line: usize,
    done: TokenStream,
    head: TokenStream,
    body: TokenStream,
}

impl Block {
    fn new(kind: BlockKind, line: usize, head: TokenStream) -> Self {
        Self { kind, line, head, done: TokenStream::new(), body: TokenStream::new() }
    }

    /// `@else`/`@elseif`: files the current branch and starts the one headed by `head`.
    fn start_branch(&mut self, head: TokenStream) {
        let (old, body) = (std::mem::replace(&mut self.head, head), std::mem::take(&mut self.body));
        self.done.extend(quote!(#old { #body } else));
    }

    fn close_block(self) -> TokenStream {
        let Self { done, head, body, .. } = self;
        quote!(#done #head { #body })
    }
}

type ChildArguments = (Path, Option<Expr>, Vec<(String, Expr)>);

pub(crate) struct CodeGenerator {
    /// The root block, then the open ones.
    stack: Vec<Block>,
    children: Vec<Path>,
    /// How many `@rw` came before, for their default keys.
    nested: usize,
    /// Text not yet written into a block.
    literal: String,
    /// `false` for `template!`, which has neither errors nor children.
    for_component: bool,
}

impl CodeGenerator {
    pub(crate) fn compile_source(source: &str, file: &str, for_component: bool) -> Result<Compiled, String> {
        let mut generator = Self {
            stack: vec![Block::new(BlockKind::Root, 1, TokenStream::new())],
            children: Vec::new(),
            nested: 0,
            literal: String::new(),
            for_component,
        };
        let mut parser = TemplateParser::new(source, file);
        while let Some(segment) = parser.read_next_segment()? {
            match segment {
                Segment::Text(text) => generator.literal.push_str(text),
                Segment::Escaped(value) => generator.write_echo(quote!(write_escaped), value),
                Segment::Unescaped(value) => generator.write_echo(quote!(write_unescaped), value),
                Segment::Directive { word, arguments } => generator
                    .apply_directive(word, arguments, parser.line)
                    .map_err(|error| parser.format_error(error))?,
            }
        }
        generator.finish_code(file)
    }

    /// Compiles the file at `path` (relative to the crate root). The code also `include_str!`s it, so
    /// that editing the view rebuilds.
    pub(crate) fn compile_file(path: &str, for_component: bool) -> Result<Compiled, String> {
        let root = std::env::var("CARGO_MANIFEST_DIR").map_err(|error| format!("CARGO_MANIFEST_DIR: {error}"))?;
        let full = std::path::Path::new(&root).join(path);
        let source = std::fs::read_to_string(&full).map_err(|error| format!("{}: {error}", full.display()))?;
        let mut compiled = Self::compile_source(&source, path, for_component)?;
        let full = full.to_str().ok_or_else(|| format!("{path}: the path is not UTF-8"))?;
        let code = compiled.code;
        compiled.code = quote!(const _: &str = include_str!(#full); #code);
        Ok(compiled)
    }

    /// `template!`.
    pub(crate) fn expand_template_function(input: TokenStream) -> TokenStream {
        let parser = |input: ParseStream| {
            let visibility: Visibility = input.parse()?;
            let signature: Signature = input.parse()?;
            input.parse::<Token![,]>()?;
            let path: LitStr = input.parse()?;
            input.parse::<Option<Token![,]>>()?;
            let compiled = Self::compile_file(&path.value(), false);
            let code = compiled.map_err(|error| syn::Error::new(path.span(), error))?.code;
            Ok(quote! {
                #[allow(unused, clippy::all)]
                #visibility #signature -> ::std::string::String {
                    let mut __buffer = ::std::string::String::new();
                    let __output = &mut __buffer;
                    #code
                    __buffer
                }
            })
        };
        parser.parse2(input).unwrap_or_else(syn::Error::into_compile_error)
    }

    /// The innermost open block, with the pending text already written into it.
    fn flush_literal(&mut self) -> &mut Block {
        let block = self.stack.last_mut().expect("root");
        if !self.literal.is_empty() {
            let literal = &self.literal;
            block.body.extend(quote!(__output.push_str(#literal);));
            self.literal.clear();
        }
        block
    }

    fn write_echo(&mut self, function: TokenStream, value: TokenStream) {
        self.flush_literal().body.extend(quote!(::rust_wire::HtmlEscaper::#function(__output, &(#value));));
    }

    fn apply_directive(&mut self, word: &str, arguments: TokenStream, line: usize) -> Result<(), String> {
        if !self.for_component && matches!(word, "rw" | "error" | "enderror") {
            return Err(format!("`@{word}` only works in a component view"));
        }
        let in_loop = self.stack.iter().any(|block| block.kind == BlockKind::Foreach);
        let top = self.flush_literal();
        let stray = || format!("unexpected `@{word}`");
        match word {
            "if" => self.stack.push(Block::new(BlockKind::If { has_else: false }, line, quote!(if #arguments))),
            "elseif" | "else" => {
                if top.kind != (BlockKind::If { has_else: false }) {
                    return Err(stray());
                }
                if word == "else" {
                    top.kind = BlockKind::If { has_else: true };
                    top.start_branch(TokenStream::new());
                } else {
                    top.start_branch(quote!(if #arguments));
                }
            }
            "foreach" => self.stack.push(Block::new(BlockKind::Foreach, line, quote!(for #arguments))),
            "error" => {
                // Owned, so the body can still borrow `__renderer` mutably for `@rw`.
                let head = quote!(if let ::core::option::Option::Some(__message) =
                    __renderer.get_error(#arguments).map(::std::string::String::from));
                let mut block = Block::new(BlockKind::Error, line, head);
                block.body = quote!(let message: &str = &__message;);
                self.stack.push(block);
            }
            "endif" | "endforeach" | "enderror" => {
                let closes = match word {
                    "endif" => matches!(top.kind, BlockKind::If { .. }),
                    "endforeach" => top.kind == BlockKind::Foreach,
                    _ => top.kind == BlockKind::Error,
                };
                if !closes {
                    return Err(stray());
                }
                let code = self.stack.pop().expect("not root").close_block();
                self.stack.last_mut().expect("root").body.extend(code);
            }
            _ => self.write_child(arguments, in_loop)?,
        }
        Ok(())
    }

    fn write_child(&mut self, arguments: TokenStream, in_loop: bool) -> Result<(), String> {
        let (path, key, parameters) =
            Self::parse_child_arguments.parse2(arguments).map_err(|error| format!("`@rw`: {error}"))?;
        let key = match key {
            Some(key) => quote!((#key).to_string()),
            None if in_loop => return Err("`@rw` inside `@foreach` needs `key = ..`".to_owned()),
            None => {
                // Prefixed so a position never collides with a user's numeric key.
                let position = format!("rw-{}", self.nested);
                quote!(::std::string::String::from(#position))
            }
        };
        self.nested += 1;
        let names = parameters.iter().map(|(name, _)| name);
        let values = parameters.iter().map(|(_, value)| value);
        self.stack.last_mut().expect("root").body.extend(quote! {
            __renderer
                .render_child::<#path>(__output, #key, ::rust_wire::__private::serde_json::json!({ #(#names: (#values)),* }))
                .await?;
        });
        if !self.children.iter().any(|seen| quote!(#seen).to_string() == quote!(#path).to_string()) {
            self.children.push(path);
        }
        Ok(())
    }

    /// `Type, key = expression, name = expression, ..`
    fn parse_child_arguments(input: ParseStream) -> syn::Result<ChildArguments> {
        let path = input.parse()?;
        let (mut key, mut parameters) = (None, Vec::new());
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
                parameters.push((name, value));
            }
        }
        Ok((path, key, parameters))
    }

    fn finish_code(mut self, file: &str) -> Result<Compiled, String> {
        let open = self.stack.last().expect("root");
        if open.kind != BlockKind::Root {
            let name = match open.kind {
                BlockKind::If { .. } => "if",
                BlockKind::Foreach => "foreach",
                _ => "error",
            };
            return Err(format!("{file}:{}: `@{name}` is never closed", open.line));
        }
        let code = std::mem::take(&mut self.flush_literal().body);
        Ok(Compiled { code, children: self.children })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compile(source: &str) -> String {
        let compiled = CodeGenerator::compile_source(source, "v.rw", true);
        compiled.unwrap_or_else(|error| panic!("{error}")).code.to_string()
    }

    fn compile_error(source: &str) -> String {
        CodeGenerator::compile_source(source, "v.rw", true).err().expect("should not compile")
    }

    fn render_tokens(tokens: TokenStream) -> String {
        tokens.to_string()
    }

    #[test]
    fn echoes_and_comments() {
        assert_eq!(
            compile("a{{ self.x }}{!! y !!}{{-- no @if( --}}b{c"),
            render_tokens(quote! {
                __output.push_str("a");
                ::rust_wire::HtmlEscaper::write_escaped(__output, &(self.x));
                ::rust_wire::HtmlEscaper::write_unescaped(__output, &(y));
                __output.push_str("b{c");
            })
        );
    }

    #[test]
    fn blocks() {
        assert_eq!(
            compile("@if(a == \")\")1@elseif(b(')'))2@else 3@endif@foreach(x in y)@@@endforeach"),
            render_tokens(quote! {
                if a == ")" { __output.push_str("1"); }
                else if b(')') { __output.push_str("2"); }
                else { __output.push_str(" 3"); }
                for x in y { __output.push_str("@"); }
            })
        );
        let code = compile("@error(\"name\"){{ message }}@enderror");
        assert!(code.contains("__renderer . get_error (\"name\")"), "{code}");
        assert!(code.contains("let message : & str = & __message ;"), "{code}");
    }

    #[test]
    fn other_at_signs_are_text() {
        let text = "a@b.com @media @iffy( @if (x) @elsewhere @rw @";
        assert_eq!(compile(text), render_tokens(quote!(__output.push_str(#text);)));
        let text = "@@if(x)";
        assert_eq!(compile(text), render_tokens(quote!(__output.push_str("@if(x)");)));
    }

    #[test]
    fn children() {
        let source = "@rw(Form)@foreach(i in x)@rw(a::Row, key = i, n = i + 1)@endforeach@rw(Form)";
        let compiled = CodeGenerator::compile_source(source, "v", true).unwrap_or_else(|error| panic!("{error}"));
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
            let error = compile_error(source);
            assert!(error.starts_with(&format!("v.rw:{line}: ")) && error.contains(message), "{source:?}: {error}");
        }
        for source in ["@rw(A)", "@error(\"x\")@enderror"] {
            assert!(CodeGenerator::compile_source(source, "v", false).is_err());
        }
    }
}
