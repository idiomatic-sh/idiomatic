//! Merge parser lexemes and trivia lazily while the Oxc program is live.
use super::super::schemas;
use super::super::types::{Context, Ownership};
use super::SyntaxOxcWriterReader;
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;

use oxc_parser::ParserReturn;

use oxc_span::Span;
use ryo_language::{
    ByteSpan, Instruments, PointName, TokenProjection, TokenText, TreeReadServicePort as TreeRead,
};

/// Refine lexemes whose grammar depends on the containing node.
fn lexical_kind(owner: Ownership, kind: Kind) -> Kind {
    let Kind::Token(token) = kind else {
        return kind;
    };
    let token = match (owner.context, token) {
        (Context::JsxName, Token::Identifier | Token::Keyword | Token::Boolean | Token::Null) => {
            Token::JsxIdentifier
        }
        (Context::JsxString, Token::String) => Token::JsxText,
        (Context::ImportOptions, Token::Identifier) => Token::Keyword,
        (Context::Identifier, Token::Keyword | Token::Boolean | Token::Null) => Token::Identifier,
        _ => token,
    };
    Kind::Token(token)
}

/// ECMAScript whitespace includes a byte order mark.
fn space(character: char) -> bool {
    character.is_whitespace() || character == '\u{feff}'
}

/// Split unlexed bytes at transitions between whitespace and recovery text.
fn gap(source: &str, start: u32, limit: u32) -> (Span, Kind) {
    let bytes = Span::new(start, limit).source_text(source);
    let whitespace = bytes.starts_with(space);
    let length = bytes
        .find(|character| space(character) != whitespace)
        .unwrap_or(bytes.len());
    let end = start + u32::try_from(length).unwrap_or(u32::MAX);
    (
        Span::new(start, end),
        Kind::Extra(if whitespace {
            Extra::Whitespace
        } else {
            Extra::Error
        }),
    )
}

/// Project a live parser token stream after the root closes.
pub(in super::super) trait TokenProjectionServicePort {
    /// Feed one suffix directly from parser lexemes, comments and unlexed ranges.
    fn project_tokens(&mut self, parsed: &ParserReturn<'_>);
}

impl<I: Instruments, R, D, Tree: TreeRead> TokenProjectionServicePort
    for SyntaxOxcWriterReader<'_, '_, I, R, D, Tree>
{
    fn project_tokens(&mut self, parsed: &ParserReturn<'_>) {
        let source = self.prefix;
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            "::",
            stringify!(SyntaxOxcWriterReader.project_tokens)
        )));
        let mut tokens = parsed
            .tokens
            .iter()
            .filter(|token| token.start() < token.end())
            .peekable();
        let mut trivia = parsed
            .program
            .hashbang
            .iter()
            .map(|hashbang| (hashbang.span, Kind::Extra(Extra::Hashbang)))
            .chain(parsed.program.comments.iter().map(|comment| {
                (
                    comment.span,
                    Kind::Token(if comment.is_line() {
                        Token::Line
                    } else {
                        Token::Block
                    }),
                )
            }))
            .peekable();
        let readable = u32::try_from(source.len()).unwrap_or(u32::MAX);
        let mut cursor = 0;
        let mut errors = Vec::new();
        let lexemes = std::iter::from_fn(|| {
            let next = tokens.peek().map_or(readable, |token| token.start());
            let comment = trivia.peek().map_or(readable, |entry| entry.0.start);
            let (span, kind) = if cursor < next.min(comment) {
                gap(source, cursor, next.min(comment))
            } else if comment <= next && trivia.peek().is_some() {
                trivia.next()?
            } else {
                let token = tokens.next()?;
                let span = token.span();
                let kind = match schemas::token_kind(token.kind()) {
                    Ok(mapped) => Kind::Token(mapped),
                    Err(unknown) => {
                        errors.push((span, format!("unrecognized parser token: {unknown:?}")));
                        Kind::Extra(Extra::Error)
                    }
                };
                (span, kind)
            };
            cursor = span.end;
            Some((span, kind))
        });
        let suffix = (readable < self.length)
            .then(|| (Span::new(readable, self.length), Kind::Extra(Extra::Error)));
        let mut owners = self.projection.owners.iter().peekable();
        let counts = &mut self.projection.token_counts;
        counts.resize(self.builder.kind_codes().len(), 0);
        let mut valid = true;
        let _published = self
            .builder
            .materialize_tokens(lexemes.chain(suffix).map_while(|(span, kind)| {
                while owners.peek().is_some_and(|owner| owner.end <= span.start) {
                    let _covered = owners.next();
                }
                let Some(&&owner) = owners.peek() else {
                    valid = false;
                    return None;
                };
                let Some(count) =
                    counts.get_mut(usize::try_from(u32::from(owner.parent)).unwrap_or(usize::MAX))
                else {
                    valid = false;
                    return None;
                };
                let ordinal = owner.preceding_nodes + *count;
                *count += 1;
                Some(TokenProjection {
                    parent: owner.parent,
                    ordinal: ordinal.into(),
                    kind: syntax_types::kind_bits(lexical_kind(owner, kind)),
                    field: 0_u16.into(),
                    span: ByteSpan {
                        start: span.start.into(),
                        end: span.end.into(),
                    },
                    text: TokenText::AsWritten,
                })
            }));
        assert!(valid, "each parser token must have a numbered parent");
        for (span, message) in errors {
            self.builder
                .diagnose(span.start.into(), span.end.into(), message.as_str().into());
        }
        self.instruments.leave(mark, &[]);
    }
}
