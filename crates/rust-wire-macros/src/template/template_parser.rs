//! Splits `.rw` text into what the code generator consumes.

use proc_macro2::TokenStream;

/// A piece of a template.
pub(crate) enum Segment<'template> {
    /// Literal text.
    Text(&'template str),
    /// `{{ .. }}`
    Escaped(TokenStream),
    /// `{!! .. !!}`
    Unescaped(TokenStream),
    /// `@word` or `@word(arguments)`; `arguments` is empty for the former.
    Directive { word: &'template str, arguments: TokenStream },
}

pub(crate) struct TemplateParser<'template> {
    source: &'template str,
    file: &'template str,
    rest: &'template str,
    /// Line of the segment last read.
    pub(crate) line: usize,
}

impl<'template> TemplateParser<'template> {
    pub(crate) fn new(source: &'template str, file: &'template str) -> Self {
        Self { source, file, rest: source, line: 1 }
    }

    /// An error pointing at the current segment.
    pub(crate) fn format_error(&self, message: impl std::fmt::Display) -> String {
        format!("{}:{}: {message}", self.file, self.line)
    }

    pub(crate) fn read_next_segment(&mut self) -> Result<Option<Segment<'template>>, String> {
        loop {
            let rest = self.rest;
            if rest.is_empty() {
                return Ok(None);
            }
            let Some(at) = rest.find(['@', '{']) else {
                self.rest = "";
                return Ok(Some(Segment::Text(rest)));
            };
            if at > 0 {
                self.rest = &rest[at..];
                return Ok(Some(Segment::Text(&rest[..at])));
            }
            self.line = 1 + self.source[..self.source.len() - rest.len()].matches('\n').count();

            if let Some(after) = rest.strip_prefix("{{--") {
                let end = after.find("--}}").ok_or_else(|| self.format_error("unclosed `{{--`"))?;
                self.rest = &after[end + 4..];
                continue;
            }
            // ponytail: an expression containing "}}" ends early, move it to a method.
            if let Some(after) = rest.strip_prefix("{!!") {
                return Ok(Some(Segment::Unescaped(self.read_echo(after, "{!!", "!!}")?)));
            }
            if let Some(after) = rest.strip_prefix("{{") {
                return Ok(Some(Segment::Escaped(self.read_echo(after, "{{", "}}")?)));
            }
            if let Some(after) = rest.strip_prefix("@@") {
                self.rest = after;
                return Ok(Some(Segment::Text("@")));
            }

            let after = &rest[1..];
            let is_end = |character: char| !(character.is_alphanumeric() || character == '_');
            let word = &after[..after.find(is_end).unwrap_or(after.len())];
            let after = &after[word.len()..];
            let takes_arguments = matches!(word, "if" | "elseif" | "foreach" | "error" | "rw");
            let bare = matches!(word, "else" | "endif" | "endforeach" | "enderror");
            if !rest.starts_with('@') || !(bare || takes_arguments && after.starts_with('(')) {
                self.rest = &rest[1..];
                return Ok(Some(Segment::Text(&rest[..1])));
            }
            let arguments = if takes_arguments {
                let end = Self::find_closing_parenthesis(after)
                    .ok_or_else(|| self.format_error(format!("unclosed `@{word}(`")))?;
                self.rest = &after[end + 1..];
                self.parse_tokens(&after[1..end])?
            } else {
                self.rest = after;
                TokenStream::new()
            };
            return Ok(Some(Segment::Directive { word, arguments }));
        }
    }

    fn read_echo(&mut self, after: &'template str, open: &str, close: &str) -> Result<TokenStream, String> {
        let end = after.find(close).ok_or_else(|| self.format_error(format!("unclosed `{open}`")))?;
        let value = self.parse_tokens(&after[..end])?;
        self.rest = &after[end + close.len()..];
        Ok(value)
    }

    fn parse_tokens(&self, text: &str) -> Result<TokenStream, String> {
        match text.parse::<TokenStream>() {
            Ok(tokens) if !tokens.is_empty() => Ok(tokens),
            _ => Err(self.format_error(format!("invalid Rust expression `{}`", text.trim()))),
        }
    }

    /// The index of the `)` matching the `(` that starts `text`.
    // ponytail: no raw strings or lifetimes inside directive arguments, parse with syn if they are ever needed.
    fn find_closing_parenthesis(text: &str) -> Option<usize> {
        let mut depth = 0;
        let mut characters = text.char_indices();
        while let Some((index, character)) = characters.next() {
            match character {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(index);
                    }
                }
                '"' | '\'' => loop {
                    match characters.next()?.1 {
                        '\\' => {
                            characters.next()?;
                        }
                        end if end == character => break,
                        _ => {}
                    }
                },
                _ => {}
            }
        }
        None
    }
}
