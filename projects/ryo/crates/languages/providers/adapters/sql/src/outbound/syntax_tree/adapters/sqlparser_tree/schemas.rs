//! Pure schema conversions between `sqlparser` tokens, spans, and SQL domain kinds.

use super::types::{
    AlterViewOpRef, LineBytePos, LineCharMap, LineIndex, LineStart, OffsetOverflow,
    OptionalCollateExpr, OwnedAlterViewOp, OwnedCollateExpr, OwnedSchemaStmt, SchemaStmtRef,
    SqlSource, Utf8ColByte, Utf8ColIdx,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::TokenSignificance;
use ryo_language::{ByteSpan, Flag, Offset};
use sqlparser::ast::{AlterViewOperation, BinaryOperator, Statement, UnaryOperator};
use sqlparser::keywords::Keyword;
use sqlparser::tokenizer::{Location, Span, Token, Whitespace, Word};

/// Wire-level half-open SQL byte span converted into domain `ByteSpan`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SqlSpanSchema {
    /// Inclusive start byte offset.
    pub start: Offset,
    /// Exclusive end byte offset.
    pub end: Offset,
}

impl From<SqlSpanSchema> for ByteSpan {
    fn from(raw: SqlSpanSchema) -> Self {
        if raw.end < raw.start {
            Self {
                start: raw.start,
                end: raw.start,
            }
        } else {
            Self {
                start: raw.start,
                end: raw.end,
            }
        }
    }
}

/// Convert a validated `u32` byte offset or arena index into `usize` without lossy fallbacks.
#[inline]
pub(super) fn u32_to_usize(value: u32) -> usize {
    if let Ok(wide) = usize::try_from(value) {
        return wide;
    }
    assert!(
        usize::try_from(value).is_ok(),
        "SQL u32 value {value} cannot be represented in usize on this platform"
    );
    std::process::abort()
}

/// Convert a validated `u64` 0-based line or column index into `usize` without lossy fallbacks.
#[inline]
pub(super) fn u64_to_usize(value: u64) -> usize {
    if let Ok(wide) = usize::try_from(value) {
        return wide;
    }
    assert!(
        usize::try_from(value).is_ok(),
        "SQL u64 location index {value} cannot be represented in usize"
    );
    std::process::abort()
}

/// Convert a validated `usize` arena, line, or token index into `u32` without silent saturation.
#[inline]
pub(super) fn checked_u32(value: usize) -> u32 {
    if let Ok(narrow) = u32::try_from(value) {
        return narrow;
    }
    assert!(
        u32::try_from(value).is_ok(),
        "SQL arena/offset value {value} exceeded u32::MAX despite open_tree length check"
    );
    std::process::abort()
}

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
enum TokenMatchSchema {
    /// Token did not match this category.
    Absent,
    /// Matched closed SQL token kind.
    Matched(SqlToken),
}

/// Map SQL punctuation and operator tokens to closed `SqlToken` kinds.
const fn punctuation_token_kind(token: &Token) -> Kind {
    match operator_token_kind(token) {
        TokenMatchSchema::Matched(op) => Kind::Token(op),
        TokenMatchSchema::Absent => match delimiter_token_kind(token) {
            TokenMatchSchema::Matched(delim) => Kind::Token(delim),
            TokenMatchSchema::Absent => Kind::Token(SqlToken::Other),
        },
    }
}

/// Map SQL comparison and arithmetic operator tokens.
const fn operator_token_kind(token: &Token) -> TokenMatchSchema {
    if matches!(token, Token::Eq) {
        TokenMatchSchema::Matched(SqlToken::Eq)
    } else if matches!(token, Token::Neq) {
        TokenMatchSchema::Matched(SqlToken::Neq)
    } else if matches!(token, Token::Lt) {
        TokenMatchSchema::Matched(SqlToken::Lt)
    } else if matches!(token, Token::Gt) {
        TokenMatchSchema::Matched(SqlToken::Gt)
    } else if matches!(token, Token::LtEq) {
        TokenMatchSchema::Matched(SqlToken::LtEq)
    } else if matches!(token, Token::GtEq) {
        TokenMatchSchema::Matched(SqlToken::GtEq)
    } else if matches!(token, Token::Plus) {
        TokenMatchSchema::Matched(SqlToken::Plus)
    } else if matches!(token, Token::Minus) {
        TokenMatchSchema::Matched(SqlToken::Minus)
    } else if matches!(token, Token::Mul) {
        TokenMatchSchema::Matched(SqlToken::Mul)
    } else if matches!(token, Token::Div) {
        TokenMatchSchema::Matched(SqlToken::Div)
    } else if matches!(token, Token::Mod) {
        TokenMatchSchema::Matched(SqlToken::Mod)
    } else {
        TokenMatchSchema::Absent
    }
}

/// Map SQL delimiter, cast, concat, and placeholder tokens.
const fn delimiter_token_kind(token: &Token) -> TokenMatchSchema {
    if matches!(token, Token::DoubleColon) {
        TokenMatchSchema::Matched(SqlToken::DoubleColon)
    } else if matches!(token, Token::StringConcat) {
        TokenMatchSchema::Matched(SqlToken::StringConcat)
    } else if matches!(token, Token::LParen) {
        TokenMatchSchema::Matched(SqlToken::LParen)
    } else if matches!(token, Token::RParen) {
        TokenMatchSchema::Matched(SqlToken::RParen)
    } else if matches!(token, Token::LBracket) {
        TokenMatchSchema::Matched(SqlToken::LBracket)
    } else if matches!(token, Token::RBracket) {
        TokenMatchSchema::Matched(SqlToken::RBracket)
    } else if matches!(token, Token::Comma) {
        TokenMatchSchema::Matched(SqlToken::Comma)
    } else if matches!(token, Token::SemiColon) {
        TokenMatchSchema::Matched(SqlToken::SemiColon)
    } else if matches!(token, Token::Period) {
        TokenMatchSchema::Matched(SqlToken::Period)
    } else if matches!(token, Token::Colon) {
        TokenMatchSchema::Matched(SqlToken::Colon)
    } else if matches!(token, Token::Placeholder(_)) {
        TokenMatchSchema::Matched(SqlToken::Placeholder)
    } else {
        TokenMatchSchema::Absent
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

/// Pattern matching `sqlparser::ast::Statement` schema-DDL variants confined inside `schemas.rs`.
macro_rules! match_schema_stmt_variants {
    () => {
        sqlparser::ast::Statement::AlterSchema(_) | sqlparser::ast::Statement::CreateSchema { .. }
    };
}

/// Classify a borrowed `AlterViewOperation` (confining `SetSchema` inside `schemas.rs`).
pub(super) fn classify_alter_view_op(op: &AlterViewOperation) -> AlterViewOpRef<'_> {
    match op {
        AlterViewOperation::As {
            query,
            with_options,
            ..
        } => AlterViewOpRef::As {
            query,
            with_options,
        },
        AlterViewOperation::AlterColumn { op, .. } => AlterViewOpRef::AlterColumn(op),
        AlterViewOperation::SetOptions { options } => AlterViewOpRef::SetOptions(options),
        AlterViewOperation::OwnerTo(_)
        | AlterViewOperation::RenameColumn { .. }
        | AlterViewOperation::RenameTo { .. }
        | AlterViewOperation::SetSchema { .. }
        | AlterViewOperation::ResetOptions { .. } => AlterViewOpRef::Noop,
    }
}

/// Decompose an owned `AlterViewOperation` (confining `SetSchema` inside `schemas.rs`).
pub(super) fn take_alter_view_op(op: AlterViewOperation) -> OwnedAlterViewOp {
    match op {
        AlterViewOperation::As {
            query,
            with_options,
            ..
        } => OwnedAlterViewOp::As {
            query,
            with_options,
        },
        AlterViewOperation::AlterColumn { op, .. } => OwnedAlterViewOp::AlterColumn(Box::new(op)),
        AlterViewOperation::SetOptions { options } => OwnedAlterViewOp::SetOptions(options),
        AlterViewOperation::OwnerTo(_)
        | AlterViewOperation::RenameColumn { .. }
        | AlterViewOperation::RenameTo { .. }
        | AlterViewOperation::SetSchema { .. }
        | AlterViewOperation::ResetOptions { .. } => OwnedAlterViewOp::Noop,
    }
}

/// Classify borrowed schema-DDL statements (`AlterSchema` and `CreateSchema`) inside `schemas.rs`.
pub(super) fn classify_schema_stmt(stmt: &Statement) -> SchemaStmtRef<'_> {
    if matches!(stmt, Statement::AlterSchema(_)) {
        SchemaStmtRef::AlterLeaf
    } else if let Statement::CreateSchema {
        schema_name,
        default_collate_spec,
        ..
    } = stmt
    {
        SchemaStmtRef::Create {
            name: schema_name,
            default_collate_spec: match default_collate_spec.as_ref() {
                Some(expr) => OptionalCollateExpr::Present(expr),
                None => OptionalCollateExpr::Absent,
            },
        }
    } else {
        SchemaStmtRef::Other
    }
}

/// Decompose owned schema-DDL statements (`AlterSchema` and `CreateSchema`) inside `schemas.rs`.
pub(super) fn take_schema_stmt(stmt: Statement) -> OwnedSchemaStmt {
    if let Statement::CreateSchema {
        with,
        options,
        default_collate_spec,
        ..
    } = stmt
    {
        let collected = with
            .into_iter()
            .flatten()
            .chain(options.into_iter().flatten())
            .collect();
        OwnedSchemaStmt::Create {
            options: collected,
            default_collate_spec: match default_collate_spec {
                Some(expr) => OwnedCollateExpr::Present(Box::new(expr)),
                None => OwnedCollateExpr::Absent,
            },
        }
    } else {
        OwnedSchemaStmt::Leaf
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
        return Err(OffsetOverflow(local_byte));
    };
    match u32::from(bom).checked_add(local) {
        Some(total) => Ok(Offset::from(total)),
        None => Err(OffsetOverflow(local_byte)),
    }
}

/// Single-pass scanner state for building `LineIndex` without nested loops.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LineScanSchema {
    /// Scanning a line assuming pure 7-bit ASCII until a high byte appears.
    Ascii,
    /// Recording UTF-8 character-start offsets for the current non-ASCII line.
    Utf8(Utf8ColIdx),
}

/// Populate `out` with O(1) line starts and per-line UTF-8 column-to-byte tables in one O(L) pass.
pub(super) fn build_line_index(source: SqlSource<'_>, out: &mut LineIndex) {
    out.lines.clear();
    out.utf8_col_bytes.clear();
    #[cfg(test)]
    {
        out.utf8_index_steps.0 = 0_usize;
    }
    let bytes = source.0.as_bytes();
    let mut idx = 0_usize;
    let mut line_start = 0_usize;
    let mut scan = LineScanSchema::Ascii;
    while let Some(&byte) = bytes.get(idx) {
        match scan {
            LineScanSchema::Ascii => {
                if byte >= 0x80_u8 {
                    let table_start = Utf8ColIdx(checked_u32(out.utf8_col_bytes.len()));
                    idx = line_start;
                    scan = LineScanSchema::Utf8(table_start);
                } else if byte == b'\n' {
                    out.lines.push(LineStart {
                        start: LineBytePos(checked_u32(line_start)),
                        chars: LineCharMap::Ascii,
                    });
                    idx = idx.saturating_add(1_usize);
                    line_start = idx;
                } else {
                    idx = idx.saturating_add(1_usize);
                }
            }
            LineScanSchema::Utf8(table_start) => {
                if (byte & 0xC0_u8) != 0x80_u8 {
                    #[cfg(test)]
                    {
                        out.utf8_index_steps.0 = out.utf8_index_steps.0.saturating_add(1_usize);
                    }
                    out.utf8_col_bytes
                        .push(Utf8ColByte(checked_u32(idx.saturating_sub(line_start))));
                }
                idx = idx.saturating_add(1_usize);
                if byte == b'\n' {
                    out.lines.push(LineStart {
                        start: LineBytePos(checked_u32(line_start)),
                        chars: LineCharMap::Utf8 {
                            start: table_start,
                            end: Utf8ColIdx(checked_u32(out.utf8_col_bytes.len())),
                        },
                    });
                    line_start = idx;
                    scan = LineScanSchema::Ascii;
                }
            }
        }
    }
    let chars = match scan {
        LineScanSchema::Ascii => LineCharMap::Ascii,
        LineScanSchema::Utf8(table_start) => LineCharMap::Utf8 {
            start: table_start,
            end: Utf8ColIdx(checked_u32(out.utf8_col_bytes.len())),
        },
    };
    out.lines.push(LineStart {
        start: LineBytePos(checked_u32(line_start)),
        chars,
    });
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
    let line_idx = u64_to_usize(loc.line.saturating_sub(1_u64));
    let Some(&entry) = line_index.lines.get(line_idx) else {
        return to_offset(source.0.len(), bom);
    };
    let line_start = u32_to_usize(entry.start.0);
    let line_end = match line_index.lines.get(line_idx.saturating_add(1_usize)) {
        Some(next) => u32_to_usize(next.start.0),
        None => source.0.len(),
    };
    let line_len = line_end.saturating_sub(line_start);
    let target_chars = u64_to_usize(loc.column.saturating_sub(1_u64));
    let col_bytes = match entry.chars {
        LineCharMap::Ascii => target_chars.min(line_len),
        LineCharMap::Utf8 { start, end } => {
            let lo = u32_to_usize(start.0);
            let hi = u32_to_usize(end.0);
            match line_index
                .utf8_col_bytes
                .get(lo..hi)
                .and_then(|table| table.get(target_chars))
            {
                Some(&off) => u32_to_usize(off.0),
                None => line_len,
            }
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
    ByteSpan::from(SqlSpanSchema { start, end })
}

/// Convert a byte index inside the BOM-stripped source into an original-file `Offset` after `validate_source_len`.
#[inline]
pub(super) fn to_offset(local_byte: usize, bom: Offset) -> Offset {
    if let Ok(offset) = checked_offset(local_byte, bom) {
        return offset;
    }
    assert!(
        checked_offset(local_byte, bom).is_ok(),
        "SQL offset {local_byte} plus BOM {} exceeded u32::MAX despite open_tree length check",
        u32::from(bom)
    );
    std::process::abort()
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
