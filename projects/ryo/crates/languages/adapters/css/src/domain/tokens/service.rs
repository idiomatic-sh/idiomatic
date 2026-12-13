//! CSS token pairing and decoding of plain and functional URL tokens.

use super::interface::Tokens;
use super::types::Token;
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::Syntax;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use ryo_language::TreeRead as _;
use ryo_language::{Instruments, NameText, PointName, Position};

/// The mirror of an opening token (§5.3): the `)-token` of a `(-token` or a `function-token`, the `]-token` of a `[-token`, the
/// `}-token` of a `{-token`; nothing for any other token.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) const fn mirror(token: Token) -> Option<Token> {
    match token {
        Token::Function | Token::LeftParenthesis => Some(Token::RightParenthesis),
        Token::LeftSquare => Some(Token::RightSquare),
        Token::LeftCurly => Some(Token::RightCurly),
        Token::Ident
        | Token::AtKeyword
        | Token::Hash
        | Token::String
        | Token::BadString
        | Token::Url
        | Token::BadUrl
        | Token::Delim
        | Token::Number
        | Token::Percentage
        | Token::Dimension
        | Token::UnicodeRange
        | Token::Whitespace
        | Token::Cdo
        | Token::Cdc
        | Token::Colon
        | Token::Semicolon
        | Token::Comma
        | Token::RightSquare
        | Token::RightParenthesis
        | Token::RightCurly => None,
    }
}

/// Reads CSS tokens with the provider's syntax view and measuring kit.
#[derive(Clone, Debug)]
pub(crate) struct TokensService<V, I> {
    /// Reads syntax positions and decoded token text.
    view: V,
    /// Measures emission of one file's rows.
    instruments: I,
}

impl<V: FileView, I: Instruments> TokensService<V, I> {
    /// Bind the provider's view and kit once for all files.
    pub(crate) const fn new(view: V, instruments: I) -> Self {
        Self { view, instruments }
    }
}

impl<V: FileView, I: Instruments> Tokens for TokensService<V, I> {
    fn emit_url_rows<'a>(
        &self,
        syntax: &Syntax<'a, impl Instruments>,
        mut emit: impl FnMut(Position, NameText<'a>),
    ) {
        let plain = syntax.table.ids_of_kind(kind_bits(Kind::Token(Token::Url)));
        let functions = syntax
            .table
            .ids_of_kind(kind_bits(Kind::Node(Node::Function)));
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(emit_url_rows)
        )));
        for &at in plain {
            if let Some(target) = self.view.decoded(syntax, at) {
                emit(at, target);
            }
        }
        for &at in functions {
            let token = self
                .view
                .children(syntax, at)
                .find(|child| self.view.kind(syntax, *child) == Kind::Token(Token::Function));
            if let Some(token) = token
                && let Some(target) = self.view.decoded(syntax, token)
            {
                emit(at, target);
            }
        }
        self.instruments.leave(mark, &[]);
    }
}
