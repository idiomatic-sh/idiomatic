//! Pure schema conversions between `sqlparser` tokens, spans, and SQL domain kinds.

use super::types::{LineCharMap, LineIndex, LineStart, OffsetOverflow, SqlSource};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::TokenSignificance;
use ryo_language::{ByteSpan, Flag, Offset};
use sqlparser::ast::{BinaryOperator, UnaryOperator};
use sqlparser::keywords::Keyword;
use sqlparser::tokenizer::{Location, Span, Token, Whitespace, Word};

/// Map a `sqlparser::tokenizer::Token` to its closed SQL vocabulary `Kind`.
pub(super) fn token_kind(token: &Token) -> Kind {
    if let Token::Word(word) = token {
        word_token_kind(word)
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
const fn word_token_kind(word: &Word) -> Kind {
    if word.quote_style.is_some() {
        Kind::Token(SqlToken::QuotedIdent)
    } else if !matches!(word.keyword, Keyword::NoKeyword) {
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

/// Validate that the complete original source length (including BOM) fits within `Offset`.
#[inline]
pub(super) fn validate_source_len(total_bytes: usize) -> Result<Offset, WalkError> {
    match u32::try_from(total_bytes) {
        Ok(len) => Ok(Offset::from(len)),
        Err(_) => Err(WalkError::Library),
    }
}

/// Convert a BOM-stripped byte offset into a checked BOM-shifted `Offset`.
#[inline]
pub(super) fn checked_offset(local_byte: usize, bom: Offset) -> Result<Offset, OffsetOverflow> {
    let Ok(local) = u32::try_from(local_byte) else {
        return Err(OffsetOverflow);
    };
    match u32::from(bom).checked_add(local) {
        Some(total) => Ok(Offset::from(total)),
        None => Err(OffsetOverflow),
    }
}

/// Convert a validated `usize` arena, line, or token index into `u32` without silent saturation.
#[inline]
pub(super) fn checked_u32(value: usize) -> u32 {
    if let Ok(narrow) = u32::try_from(value) {
        narrow
    } else {
        let max_u32 = usize::try_from(u32::MAX).unwrap_or(usize::MAX);
        assert!(
            value <= max_u32,
            "SQL arena/offset value {value} exceeded u32::MAX despite open_tree length check"
        );
        0_u32
    }
}

/// Byte encoding observed while scanning one source line.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LineBytes {
    /// All bytes on the line are 7-bit ASCII.
    Ascii,
    /// At least one multi-byte UTF-8 sequence appeared on the line.
    Utf8,
}

/// Populate `out` with O(1) line starts and per-line UTF-8 column-to-byte tables in one O(L) pass.
pub(super) fn build_line_index(source: SqlSource<'_>, out: &mut LineIndex) {
    out.lines.clear();
    out.utf8_col_bytes.clear();
    #[cfg(test)]
    {
        out.utf8_index_steps = 0_usize;
    }
    let bytes = source.0.as_bytes();
    let mut line_start = 0_usize;
    let mut encoding = LineBytes::Ascii;
    for (idx, &byte) in bytes.iter().enumerate() {
        if byte >= 0x80_u8 {
            encoding = LineBytes::Utf8;
        }
        if byte == b'\n' {
            let line_end = idx.saturating_add(1_usize);
            match encoding {
                LineBytes::Ascii => out.push_ascii_line(line_start),
                LineBytes::Utf8 => out.push_utf8_line(source, line_start, line_end),
            }
            line_start = line_end;
            encoding = LineBytes::Ascii;
        }
    }
    match encoding {
        LineBytes::Ascii => out.push_ascii_line(line_start),
        LineBytes::Utf8 => out.push_utf8_line(source, line_start, bytes.len()),
    }
}

impl LineIndex {
    /// Append one pure-ASCII line start entry without scanning char boundaries.
    fn push_ascii_line(&mut self, line_start: usize) {
        self.lines.push(LineStart {
            start: checked_u32(line_start),
            chars: LineCharMap::Ascii,
        });
    }

    /// Append one non-ASCII line start entry and index its UTF-8 char byte offsets once.
    fn push_utf8_line(&mut self, source: SqlSource<'_>, line_start: usize, line_end: usize) {
        let table_start = checked_u32(self.utf8_col_bytes.len());
        if let Some(slice) = source.0.get(line_start..line_end) {
            for (byte_idx, _) in slice.char_indices() {
                #[cfg(test)]
                {
                    self.utf8_index_steps = self.utf8_index_steps.saturating_add(1_usize);
                }
                self.utf8_col_bytes.push(checked_u32(byte_idx));
            }
        }
        let table_end = checked_u32(self.utf8_col_bytes.len());
        self.lines.push(LineStart {
            start: checked_u32(line_start),
            chars: LineCharMap::Utf8 {
                start: table_start,
                end: table_end,
            },
        });
    }
}

/// Convert a 1-based `(line, column)` `sqlparser::tokenizer::Location` into a UTF-8 byte `Offset` in O(1).
pub(super) fn location_to_offset(
    loc: Location,
    line_index: &LineIndex,
    source: SqlSource<'_>,
    bom: Offset,
) -> Offset {
    if loc.line == 0_u64 || loc.column == 0_u64 {
        return bom;
    }
    let line_idx = usize::try_from(loc.line.saturating_sub(1_u64)).unwrap_or(usize::MAX);
    let Some(&entry) = line_index.lines.get(line_idx) else {
        return to_offset(source.0.len(), bom);
    };
    let line_start = usize::try_from(entry.start).unwrap_or(0_usize);
    let line_end = line_index
        .lines
        .get(line_idx.saturating_add(1_usize))
        .map_or(source.0.len(), |next| {
            usize::try_from(next.start).unwrap_or(source.0.len())
        });
    let line_len = line_end.saturating_sub(line_start);
    let target_chars = usize::try_from(loc.column.saturating_sub(1_u64)).unwrap_or(usize::MAX);
    let col_bytes = match entry.chars {
        LineCharMap::Ascii => target_chars.min(line_len),
        LineCharMap::Utf8 { start, end } => {
            let lo = usize::try_from(start).unwrap_or(0_usize);
            let hi = usize::try_from(end).unwrap_or(lo);
            line_index
                .utf8_col_bytes
                .get(lo..hi)
                .and_then(|table| table.get(target_chars))
                .map_or(line_len, |&off| usize::try_from(off).unwrap_or(line_len))
        }
    };
    to_offset(line_start.saturating_add(col_bytes), bom)
}

/// Convert a `sqlparser::tokenizer::Span` into a half-open UTF-8 `ByteSpan` in O(1).
pub(super) fn span_to_byte_span(
    span: Span,
    line_index: &LineIndex,
    source: SqlSource<'_>,
    bom: Offset,
) -> ByteSpan {
    let start = location_to_offset(span.start, line_index, source, bom);
    let end = location_to_offset(span.end, line_index, source, bom);
    if end < start {
        ByteSpan { start, end: start }
    } else {
        ByteSpan { start, end }
    }
}

/// Convert a byte index inside the BOM-stripped source into an original-file `Offset` after `validate_source_len`.
#[inline]
pub(super) fn to_offset(local_byte: usize, bom: Offset) -> Offset {
    if let Ok(offset) = checked_offset(local_byte, bom) {
        offset
    } else {
        let max_local = usize::try_from(u32::MAX - u32::from(bom)).unwrap_or(0_usize);
        assert!(
            local_byte <= max_local,
            "SQL offset {local_byte} plus BOM {} exceeded u32::MAX despite open_tree length check",
            u32::from(bom)
        );
        Offset::from(0_u32)
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
