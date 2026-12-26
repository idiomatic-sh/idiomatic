//! Pure schema conversions between `sqlparser` tokens, spans, and SQL domain kinds.

use super::types::{LineStart, SqlSource};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::walk::concepts::syntax_tree::schema::TokenSignificance;
use ryo_language::{ByteSpan, Flag, Offset};
use sqlparser::ast::{BinaryOperator, UnaryOperator};
use sqlparser::keywords::Keyword;
use sqlparser::tokenizer::{Location, Span, Token, Whitespace};

/// Map a `sqlparser::tokenizer::Token` to its closed SQL vocabulary `Kind`.
pub(super) fn token_kind(token: &Token) -> Kind {
    if let Token::Word(word) = token {
        let quoted = if word.quote_style.is_some() {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        word_token_kind(quoted, word.keyword)
    } else if matches!(token, Token::Number(_, _)) {
        Kind::Token(SqlToken::Number)
    } else if matches!(
        token,
        Token::SingleQuotedString(_)
            | Token::TripleSingleQuotedString(_)
            | Token::EscapedStringLiteral(_)
            | Token::NationalStringLiteral(_)
            | Token::SingleQuotedByteStringLiteral(_)
            | Token::TripleSingleQuotedByteStringLiteral(_)
            | Token::SingleQuotedRawStringLiteral(_)
            | Token::TripleSingleQuotedRawStringLiteral(_)
            | Token::QuoteDelimitedStringLiteral(_)
            | Token::NationalQuoteDelimitedStringLiteral(_)
            | Token::UnicodeStringLiteral(_)
            | Token::HexStringLiteral(_)
            | Token::Char(_)
    ) {
        Kind::Token(SqlToken::SingleQuotedString)
    } else if matches!(
        token,
        Token::DoubleQuotedString(_)
            | Token::TripleDoubleQuotedString(_)
            | Token::DoubleQuotedByteStringLiteral(_)
            | Token::TripleDoubleQuotedByteStringLiteral(_)
            | Token::DoubleQuotedRawStringLiteral(_)
            | Token::TripleDoubleQuotedRawStringLiteral(_)
    ) {
        Kind::Token(SqlToken::DoubleQuotedString)
    } else if matches!(token, Token::DollarQuotedString(_)) {
        Kind::Token(SqlToken::DollarQuotedString)
    } else if let Token::Whitespace(ws) = token {
        whitespace_kind(ws)
    } else {
        punctuation_token_kind(token)
    }
}

/// Classify a `sqlparser::tokenizer::Word` token as quoted identifier, keyword, or identifier.
fn word_token_kind(quoted: Flag, keyword: Keyword) -> Kind {
    if quoted == Flag::Raised {
        Kind::Token(SqlToken::QuotedIdent)
    } else if keyword != Keyword::NoKeyword {
        Kind::Token(SqlToken::Keyword)
    } else {
        Kind::Token(SqlToken::Ident)
    }
}

/// Map `sqlparser::tokenizer::Whitespace` to its SQL trivia `Extra`.
const fn whitespace_kind(ws: &Whitespace) -> Kind {
    match ws {
        Whitespace::Space | Whitespace::Tab => Kind::Extra(Extra::Whitespace),
        Whitespace::Newline => Kind::Extra(Extra::Newline),
        Whitespace::SingleLineComment { .. } => Kind::Extra(Extra::LineComment),
        Whitespace::MultiLineComment(_) => Kind::Extra(Extra::BlockComment),
    }
}

/// Outcome of matching a punctuation or operator token kind.
enum TokenMatch {
    /// Token did not match this category.
    Absent,
    /// Matched closed SQL token kind.
    Matched(SqlToken),
}

/// Map SQL punctuation and operator tokens to closed `SqlToken` kinds.
const fn punctuation_token_kind(token: &Token) -> Kind {
    match operator_token_kind(token) {
        TokenMatch::Matched(op) => Kind::Token(op),
        TokenMatch::Absent => match delimiter_token_kind(token) {
            TokenMatch::Matched(delim) => Kind::Token(delim),
            TokenMatch::Absent => Kind::Token(SqlToken::Other),
        },
    }
}

/// Map SQL comparison and arithmetic operator tokens.
const fn operator_token_kind(token: &Token) -> TokenMatch {
    if matches!(token, Token::Eq) {
        TokenMatch::Matched(SqlToken::Eq)
    } else if matches!(token, Token::Neq) {
        TokenMatch::Matched(SqlToken::Neq)
    } else if matches!(token, Token::Lt) {
        TokenMatch::Matched(SqlToken::Lt)
    } else if matches!(token, Token::Gt) {
        TokenMatch::Matched(SqlToken::Gt)
    } else if matches!(token, Token::LtEq) {
        TokenMatch::Matched(SqlToken::LtEq)
    } else if matches!(token, Token::GtEq) {
        TokenMatch::Matched(SqlToken::GtEq)
    } else if matches!(token, Token::Plus) {
        TokenMatch::Matched(SqlToken::Plus)
    } else if matches!(token, Token::Minus) {
        TokenMatch::Matched(SqlToken::Minus)
    } else if matches!(token, Token::Mul) {
        TokenMatch::Matched(SqlToken::Mul)
    } else if matches!(token, Token::Div) {
        TokenMatch::Matched(SqlToken::Div)
    } else if matches!(token, Token::Mod) {
        TokenMatch::Matched(SqlToken::Mod)
    } else {
        TokenMatch::Absent
    }
}

/// Map SQL delimiter, cast, concat, and placeholder tokens.
const fn delimiter_token_kind(token: &Token) -> TokenMatch {
    if matches!(token, Token::DoubleColon) {
        TokenMatch::Matched(SqlToken::DoubleColon)
    } else if matches!(token, Token::StringConcat) {
        TokenMatch::Matched(SqlToken::StringConcat)
    } else if matches!(token, Token::LParen) {
        TokenMatch::Matched(SqlToken::LParen)
    } else if matches!(token, Token::RParen) {
        TokenMatch::Matched(SqlToken::RParen)
    } else if matches!(token, Token::LBracket) {
        TokenMatch::Matched(SqlToken::LBracket)
    } else if matches!(token, Token::RBracket) {
        TokenMatch::Matched(SqlToken::RBracket)
    } else if matches!(token, Token::Comma) {
        TokenMatch::Matched(SqlToken::Comma)
    } else if matches!(token, Token::SemiColon) {
        TokenMatch::Matched(SqlToken::SemiColon)
    } else if matches!(token, Token::Period) {
        TokenMatch::Matched(SqlToken::Period)
    } else if matches!(token, Token::Colon) {
        TokenMatch::Matched(SqlToken::Colon)
    } else if matches!(token, Token::Placeholder(_)) {
        TokenMatch::Matched(SqlToken::Placeholder)
    } else {
        TokenMatch::Absent
    }
}

/// Classify a `sqlparser::tokenizer::Token` as significant syntax or trivia.
pub(super) const fn token_significance(token: &Token) -> TokenSignificance {
    if matches!(token, Token::Whitespace(_)) {
        TokenSignificance::Trivia
    } else {
        TokenSignificance::Significant
    }
}

/// Map a `sqlparser::ast::BinaryOperator` to its canonical SQL operator token kind.
pub(super) const fn binary_op_token(op: &BinaryOperator) -> SqlToken {
    match op {
        BinaryOperator::Eq => SqlToken::Eq,
        BinaryOperator::NotEq => SqlToken::Neq,
        BinaryOperator::Lt => SqlToken::Lt,
        BinaryOperator::Gt => SqlToken::Gt,
        BinaryOperator::LtEq => SqlToken::LtEq,
        BinaryOperator::GtEq => SqlToken::GtEq,
        BinaryOperator::Plus => SqlToken::Plus,
        BinaryOperator::Minus => SqlToken::Minus,
        BinaryOperator::Multiply => SqlToken::Mul,
        BinaryOperator::Divide => SqlToken::Div,
        BinaryOperator::Modulo => SqlToken::Mod,
        BinaryOperator::StringConcat => SqlToken::StringConcat,
        BinaryOperator::And
        | BinaryOperator::Or
        | BinaryOperator::Xor
        | BinaryOperator::Is
        | BinaryOperator::IsNot => SqlToken::Keyword,
        BinaryOperator::Spaceship
        | BinaryOperator::BitwiseOr
        | BinaryOperator::BitwiseAnd
        | BinaryOperator::BitwiseXor
        | BinaryOperator::DuckIntegerDivide
        | BinaryOperator::MyIntegerDivide
        | BinaryOperator::Match
        | BinaryOperator::Regexp
        | BinaryOperator::Glob
        | BinaryOperator::Custom(_)
        | BinaryOperator::PGBitwiseXor
        | BinaryOperator::PGBitwiseShiftLeft
        | BinaryOperator::PGBitwiseShiftRight
        | BinaryOperator::PGExp
        | BinaryOperator::PGOverlap
        | BinaryOperator::PGRegexMatch
        | BinaryOperator::PGRegexIMatch
        | BinaryOperator::PGRegexNotMatch
        | BinaryOperator::PGRegexNotIMatch
        | BinaryOperator::PGLikeMatch
        | BinaryOperator::PGILikeMatch
        | BinaryOperator::PGNotLikeMatch
        | BinaryOperator::PGNotILikeMatch
        | BinaryOperator::PGStartsWith
        | BinaryOperator::Arrow
        | BinaryOperator::LongArrow
        | BinaryOperator::HashArrow
        | BinaryOperator::HashLongArrow
        | BinaryOperator::AtAt
        | BinaryOperator::AtArrow
        | BinaryOperator::ArrowAt
        | BinaryOperator::HashMinus
        | BinaryOperator::AtQuestion
        | BinaryOperator::Question
        | BinaryOperator::QuestionAnd
        | BinaryOperator::QuestionPipe
        | BinaryOperator::PGCustomBinaryOperator(_)
        | BinaryOperator::Overlaps
        | BinaryOperator::DoubleHash
        | BinaryOperator::LtDashGt
        | BinaryOperator::AndLt
        | BinaryOperator::AndGt
        | BinaryOperator::LtLtPipe
        | BinaryOperator::PipeGtGt
        | BinaryOperator::AndLtPipe
        | BinaryOperator::PipeAndGt
        | BinaryOperator::LtCaret
        | BinaryOperator::GtCaret
        | BinaryOperator::QuestionHash
        | BinaryOperator::QuestionDash
        | BinaryOperator::QuestionDashPipe
        | BinaryOperator::QuestionDoublePipe
        | BinaryOperator::At
        | BinaryOperator::TildeEq
        | BinaryOperator::Assignment => SqlToken::Other,
    }
}

/// Map a `sqlparser::ast::UnaryOperator` to its canonical SQL operator token kind.
pub(super) const fn unary_op_token(op: UnaryOperator) -> SqlToken {
    match op {
        UnaryOperator::Plus => SqlToken::Plus,
        UnaryOperator::Minus => SqlToken::Minus,
        UnaryOperator::Not => SqlToken::Keyword,
        UnaryOperator::AtDashAt
        | UnaryOperator::BangNot
        | UnaryOperator::BitwiseNot
        | UnaryOperator::DoubleAt
        | UnaryOperator::Hash
        | UnaryOperator::PGAbs
        | UnaryOperator::PGCubeRoot
        | UnaryOperator::PGPostfixFactorial
        | UnaryOperator::PGPrefixFactorial
        | UnaryOperator::PGSquareRoot
        | UnaryOperator::QuestionDash
        | UnaryOperator::QuestionPipe => SqlToken::Other,
    }
}

/// Whether `node` is guaranteed to be a terminal leaf production with zero child productions.
pub(super) const fn node_is_leaf(node: Node) -> Flag {
    match node {
        Node::Wildcard
        | Node::TableAlias
        | Node::ColumnAlias
        | Node::ColumnRef
        | Node::DataType
        | Node::NumberLit
        | Node::StringLit
        | Node::BooleanLit
        | Node::NullLit => Flag::Raised,
        Node::Script
        | Node::Query
        | Node::WithClause
        | Node::Cte
        | Node::Select
        | Node::SelectItem
        | Node::SetOperation
        | Node::Values
        | Node::FromClause
        | Node::TableWithJoins
        | Node::TableRef
        | Node::DerivedTable
        | Node::Join
        | Node::JoinOn
        | Node::JoinUsing
        | Node::WhereClause
        | Node::GroupByClause
        | Node::HavingClause
        | Node::OrderByClause
        | Node::OrderByItem
        | Node::LimitClause
        | Node::OffsetClause
        | Node::InsertStmt
        | Node::UpdateStmt
        | Node::DeleteStmt
        | Node::CreateTableStmt
        | Node::CreateViewStmt
        | Node::AlterTableStmt
        | Node::OtherStmt
        | Node::BinaryExpr
        | Node::UnaryExpr
        | Node::IsNullExpr
        | Node::BetweenExpr
        | Node::InListExpr
        | Node::InSubqueryExpr
        | Node::ExistsExpr
        | Node::CaseExpr
        | Node::WhenBranch
        | Node::ElseBranch
        | Node::CastExpr
        | Node::FunctionCall
        | Node::WindowSpec
        | Node::SubqueryExpr
        | Node::NestedExpr
        | Node::OtherExpr => Flag::Lowered,
    }
}

/// Convert a 1-based `(line, column)` `sqlparser::tokenizer::Location` into a UTF-8 byte `Offset`.
pub(super) fn location_to_offset(
    loc: Location,
    line_starts: &[LineStart],
    source: SqlSource<'_>,
    bom: Offset,
) -> Offset {
    let bom_usize = usize::try_from(u32::from(bom)).unwrap_or(0_usize);
    if loc.line == 0_u64 || loc.column == 0_u64 {
        return Offset::from(u32::try_from(bom_usize).unwrap_or(u32::MAX));
    }
    let line_idx = usize::try_from(loc.line.saturating_sub(1_u64)).unwrap_or(usize::MAX);
    let Some(&LineStart(line_start_u32)) = line_starts.get(line_idx) else {
        let end = bom_usize.saturating_add(source.0.len());
        return Offset::from(u32::try_from(end).unwrap_or(u32::MAX));
    };
    let line_start = usize::try_from(line_start_u32).unwrap_or(0_usize);
    let line_end = line_starts
        .get(line_idx.saturating_add(1_usize))
        .map_or(source.0.len(), |next| {
            usize::try_from(next.0).unwrap_or(source.0.len())
        });
    let line_slice = source.0.get(line_start..line_end).unwrap_or_default();
    let target_chars = usize::try_from(loc.column.saturating_sub(1_u64)).unwrap_or(usize::MAX);
    let col_bytes = if line_slice.is_ascii() {
        target_chars.min(line_slice.len())
    } else {
        line_slice
            .char_indices()
            .nth(target_chars)
            .map_or(line_slice.len(), |(byte_idx, _)| byte_idx)
    };
    let total = bom_usize
        .saturating_add(line_start)
        .saturating_add(col_bytes);
    Offset::from(u32::try_from(total).unwrap_or(u32::MAX))
}

/// Convert a `sqlparser::tokenizer::Span` into a half-open UTF-8 `ByteSpan`.
pub(super) fn span_to_byte_span(
    span: Span,
    line_starts: &[LineStart],
    source: SqlSource<'_>,
    bom: Offset,
) -> ByteSpan {
    let start = location_to_offset(span.start, line_starts, source, bom);
    let end = location_to_offset(span.end, line_starts, source, bom);
    if end < start {
        ByteSpan { start, end: start }
    } else {
        ByteSpan { start, end }
    }
}

/// Convert a byte index inside the BOM-stripped source into an original-file `Offset`.
#[inline]
pub(super) fn to_offset(local_byte: usize, bom: Offset) -> Offset {
    let bom_usize = usize::try_from(u32::from(bom)).unwrap_or(0_usize);
    Offset::from(u32::try_from(bom_usize.saturating_add(local_byte)).unwrap_or(u32::MAX))
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
