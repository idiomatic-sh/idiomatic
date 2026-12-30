//! Checked conversions between `cssparser` wire tokens and Ryo CSS domain kinds.

use super::constants::RULE_BODY_AT_RULES;
use super::types::{
    AtRuleBody, ComponentStep, CssSlice, CssStorage, CssTextBuffer, SourcePos, TokenPieces,
    ValueShape,
};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token as Lexeme;
use cssparser::{Parser, Token};
use ryo_language::walk::concepts::syntax_tree::schema::TokenSignificance;
use ryo_language::{Flag, Offset};

/// Wire wrapper around one `cssparser::Token` for checked conversion into `Kind`.
struct TokenSchema<'a, 'i>(&'a Token<'i>);

impl From<TokenSchema<'_, '_>> for Kind {
    fn from(schema: TokenSchema<'_, '_>) -> Self {
        Self::Token(match schema.0 {
            Token::Ident(_) => Lexeme::Ident,
            Token::AtKeyword(_) => Lexeme::AtKeyword,
            Token::Hash(_) | Token::IDHash(_) => Lexeme::Hash,
            Token::QuotedString(_) => Lexeme::String,
            Token::UnquotedUrl(_) => Lexeme::Url,
            Token::Delim(_)
            | Token::IncludeMatch
            | Token::DashMatch
            | Token::PrefixMatch
            | Token::SuffixMatch
            | Token::SubstringMatch => Lexeme::Delim,
            Token::Number { .. } => Lexeme::Number,
            Token::Percentage { .. } => Lexeme::Percentage,
            Token::Dimension { .. } => Lexeme::Dimension,
            Token::WhiteSpace(_) => Lexeme::Whitespace,
            Token::Comment(_) => return Self::Extra(Extra::Comment),
            Token::Colon => Lexeme::Colon,
            Token::Semicolon => Lexeme::Semicolon,
            Token::Comma => Lexeme::Comma,
            Token::CDO => Lexeme::Cdo,
            Token::CDC => Lexeme::Cdc,
            Token::Function(_) => Lexeme::Function,
            Token::ParenthesisBlock => Lexeme::LeftParenthesis,
            Token::SquareBracketBlock => Lexeme::LeftSquare,
            Token::CurlyBracketBlock => Lexeme::LeftCurly,
            Token::BadUrl(_) => Lexeme::BadUrl,
            Token::BadString(_) => Lexeme::BadString,
            Token::CloseParenthesis => Lexeme::RightParenthesis,
            Token::CloseSquareBracket => Lexeme::RightSquare,
            Token::CloseCurlyBracket => Lexeme::RightCurly,
        })
    }
}

/// Wire wrapper around one `cssparser::Token` for checked conversion into `TokenSignificance`.
struct SignificanceSchema<'a, 'i>(&'a Token<'i>);

impl From<SignificanceSchema<'_, '_>> for TokenSignificance {
    fn from(schema: SignificanceSchema<'_, '_>) -> Self {
        match schema.0 {
            Token::WhiteSpace(_) | Token::Comment(_) => Self::Trivia,
            Token::Ident(_)
            | Token::AtKeyword(_)
            | Token::Hash(_)
            | Token::IDHash(_)
            | Token::QuotedString(_)
            | Token::UnquotedUrl(_)
            | Token::Delim(_)
            | Token::Number { .. }
            | Token::Percentage { .. }
            | Token::Dimension { .. }
            | Token::Colon
            | Token::Semicolon
            | Token::Comma
            | Token::IncludeMatch
            | Token::DashMatch
            | Token::PrefixMatch
            | Token::SuffixMatch
            | Token::SubstringMatch
            | Token::CDO
            | Token::CDC
            | Token::Function(_)
            | Token::ParenthesisBlock
            | Token::SquareBracketBlock
            | Token::CurlyBracketBlock
            | Token::BadUrl(_)
            | Token::BadString(_)
            | Token::CloseParenthesis
            | Token::CloseSquareBracket
            | Token::CloseCurlyBracket => Self::Significant,
        }
    }
}

/// Convert a `cssparser::Token` into its CSS domain `Kind`.
pub(super) fn token_kind(token: &Token<'_>) -> Kind {
    Kind::from(TokenSchema(token))
}

/// Construct an empty reusable `CssStorage` arena with zero initial heap allocations.
pub(super) const fn new_storage() -> CssStorage {
    CssStorage {
        nodes: Vec::new(),
        decoded_text: CssTextBuffer(String::new()),
        open_stack: Vec::new(),
        diagnostics: Vec::new(),
        expr_key_pool: Vec::new(),
    }
}

/// Construct one bounded `cssparser::Parser` over a source slice.
#[inline]
pub(super) fn make_parser(slice: &str) -> Parser<'_> {
    Parser::new(slice)
}

/// Convert a `cssparser::Token` into its lexical `TokenSignificance`.
pub(super) fn token_significance(token: &Token<'_>) -> TokenSignificance {
    TokenSignificance::from(SignificanceSchema(token))
}

/// How many CSS Syntax Level 3 tokens one `cssparser::Token` represents.
pub(super) const fn token_pieces(token: &Token<'_>) -> TokenPieces {
    match token {
        Token::IncludeMatch
        | Token::DashMatch
        | Token::PrefixMatch
        | Token::SuffixMatch
        | Token::SubstringMatch => TokenPieces::TwoDelims,
        Token::Ident(_)
        | Token::AtKeyword(_)
        | Token::Hash(_)
        | Token::IDHash(_)
        | Token::QuotedString(_)
        | Token::UnquotedUrl(_)
        | Token::Delim(_)
        | Token::Number { .. }
        | Token::Percentage { .. }
        | Token::Dimension { .. }
        | Token::WhiteSpace(_)
        | Token::Comment(_)
        | Token::Colon
        | Token::Semicolon
        | Token::Comma
        | Token::CDO
        | Token::CDC
        | Token::Function(_)
        | Token::ParenthesisBlock
        | Token::SquareBracketBlock
        | Token::CurlyBracketBlock
        | Token::BadUrl(_)
        | Token::BadString(_)
        | Token::CloseParenthesis
        | Token::CloseSquareBracket
        | Token::CloseCurlyBracket => TokenPieces::Whole,
    }
}

/// Classify a token encountered during CSS component-value traversal.
pub(super) const fn component_step(token: &Token<'_>) -> ComponentStep {
    match token {
        Token::WhiteSpace(_) | Token::Comment(_) => ComponentStep::Trivia,
        Token::Function(_) => ComponentStep::Function,
        Token::ParenthesisBlock | Token::SquareBracketBlock | Token::CurlyBracketBlock => {
            ComponentStep::SimpleBlock
        }
        Token::BadUrl(_)
        | Token::BadString(_)
        | Token::CloseParenthesis
        | Token::CloseSquareBracket
        | Token::CloseCurlyBracket => ComponentStep::Broken,
        Token::Ident(_)
        | Token::AtKeyword(_)
        | Token::Hash(_)
        | Token::IDHash(_)
        | Token::QuotedString(_)
        | Token::UnquotedUrl(_)
        | Token::Delim(_)
        | Token::Number { .. }
        | Token::Percentage { .. }
        | Token::Dimension { .. }
        | Token::Colon
        | Token::Semicolon
        | Token::Comma
        | Token::IncludeMatch
        | Token::DashMatch
        | Token::PrefixMatch
        | Token::SuffixMatch
        | Token::SubstringMatch
        | Token::CDO
        | Token::CDC => ComponentStep::Content,
    }
}

/// Convert a validated `u32` arena index or byte offset into `usize`.
#[inline]
pub(super) fn u32_to_usize(value: u32) -> usize {
    if let Ok(wide) = usize::try_from(value) {
        return wide;
    }
    assert!(
        usize::try_from(value).is_ok(),
        "CSS u32 index {value} does not fit in usize"
    );
    std::process::abort()
}

/// Convert a validated `usize` source byte offset or node index into `u32`.
#[inline]
pub(super) fn usize_to_u32(value: usize) -> u32 {
    if let Ok(narrow) = u32::try_from(value) {
        return narrow;
    }
    assert!(
        u32::try_from(value).is_ok(),
        "CSS index {value} exceeded u32::MAX despite open_tree length check"
    );
    std::process::abort()
}

/// Convert a BOM-stripped source byte index into a file `Offset`.
#[inline]
pub(super) fn file_offset(bom: Offset, pos: SourcePos) -> Offset {
    Offset::from(u32::from(bom).saturating_add(usize_to_u32(pos.0)))
}

/// Current byte position inside a `cssparser::Parser`.
#[inline]
pub(super) fn parser_pos(input: &Parser<'_>) -> SourcePos {
    SourcePos(input.position().byte_index())
}

/// Whether a declaration value holds a top-level `{}` block beside other content.
pub(super) fn declaration_value_shape(input: &mut Parser<'_>) -> ValueShape {
    let mut saw_block = Flag::Lowered;
    let mut count = 0_usize;
    while let Ok(token) = input.next() {
        if matches!(token, Token::CurlyBracketBlock) {
            saw_block = Flag::Raised;
        }
        count += 1;
    }
    if saw_block == Flag::Raised && count > 1 {
        ValueShape::HoldsBlock
    } else {
        ValueShape::Plain
    }
}

/// Determine whether an at-rule block parses as nested rules/declarations or component values.
pub(super) fn at_rule_body(name: CssSlice<'_>) -> AtRuleBody {
    let raw = name.0;
    let unprefixed = raw
        .strip_prefix('-')
        .and_then(|rest| rest.split_once('-'))
        .map_or(raw, |(_, rest)| rest);
    if RULE_BODY_AT_RULES
        .iter()
        .any(|known| known.eq_ignore_ascii_case(unprefixed))
    {
        AtRuleBody::Rules
    } else {
        AtRuleBody::Components
    }
}

/// Paired closing token for an opening CSS block/function token, if any.
pub(super) const fn closing_token_kind(kind: Kind) -> Kind {
    match kind {
        Kind::Token(Lexeme::Function | Lexeme::LeftParenthesis) => {
            Kind::Token(Lexeme::RightParenthesis)
        }
        Kind::Token(Lexeme::LeftSquare) => Kind::Token(Lexeme::RightSquare),
        Kind::Token(Lexeme::LeftCurly) => Kind::Token(Lexeme::RightCurly),
        Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => Kind::Extra(Extra::Error),
    }
}

/// Whether `kind` opens a nested CSS block or function.
pub(super) const fn is_opening_kind(kind: Kind) -> Flag {
    if matches!(
        kind,
        Kind::Token(
            Lexeme::Function | Lexeme::LeftParenthesis | Lexeme::LeftSquare | Lexeme::LeftCurly
        )
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
