//! Shared AST lowering cursor and span-anchoring helpers.

use super::super::constants::{DOT_SEP, DOT_STAR_SUFFIX, KW_AS};
use super::super::schemas;
use super::super::types::{
    DecodedRange, LexemeLookup, NodeLink, ObjectNames, SpanLookup, SqlLabel, SqlNode,
    SqlNodeRecord, SqlSlice, SqlSource, SqlStorage, TextBytePos, TokenLookback,
};
use super::lower_expr::CastFormatPresence;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use core::fmt::Write as _;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, NodeOperator, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};
use sqlparser::ast::{ObjectName, ObjectNamePart, TableAlias};
use sqlparser::tokenizer::Span;

/// Exact target-type and closing-parenthesis spans located for `CAST(expr AS type)`.
#[derive(Clone, Copy)]
pub(super) struct CastTailSpans {
    /// Exact source span covering the target SQL `DataType` tokens.
    pub(super) type_span: SpanLookup,
    /// Exact source span of the structurally matched closing `)` of the cast expression.
    pub(super) close_paren: SpanLookup,
}

/// Whether `word` can continue a multi-word SQL `DataType` after `::` (for example `DOUBLE PRECISION`).
fn is_sql_type_tail_keyword(word: &str) -> Flag {
    if word.eq_ignore_ascii_case("precision")
        || word.eq_ignore_ascii_case("varying")
        || word.eq_ignore_ascii_case("with")
        || word.eq_ignore_ascii_case("without")
        || word.eq_ignore_ascii_case("time")
        || word.eq_ignore_ascii_case("zone")
        || word.eq_ignore_ascii_case("local")
        || word.eq_ignore_ascii_case("array")
        || word.eq_ignore_ascii_case("unsigned")
        || word.eq_ignore_ascii_case("signed")
        || word.eq_ignore_ascii_case("character")
        || word.eq_ignore_ascii_case("set")
        || word.eq_ignore_ascii_case("int")
        || word.eq_ignore_ascii_case("integer")
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Mutable AST lowering cursor building `SqlStorage::nodes` in preorder.
pub(super) struct LowerCtx<'a> {
    /// Borrowed UTF-8 SQL source after optional BOM.
    pub(super) source: SqlSource<'a>,
    /// Optional leading BOM byte shift.
    pub(super) bom: Offset,
    /// Worker storage receiving lowered flat node records and interned decoded names.
    pub(super) storage: &'a mut SqlStorage,
    /// Exact bitset of AST production kinds allocated during lowering.
    pub(super) present_nodes: KindMask,
    /// High-water byte offset of completed statements for anchoring keyword-only leaf statements.
    pub(super) stmt_cursor: Offset,
}

impl LowerCtx<'_> {
    /// Allocate a new flat node record in `self.storage.nodes`.
    pub(super) fn alloc_node(
        &mut self,
        kind: Node,
        field: Role,
        span: ByteSpan,
        operator: NodeOperator,
        name: DecodedRange,
        qualified: DecodedRange,
    ) -> SqlNode {
        self.present_nodes
            .extend([syntax_types::kind_bits(Kind::Node(kind))]);
        let id = SqlNode(schemas::checked_u32(self.storage.nodes.len()));
        self.storage.nodes.push(SqlNodeRecord {
            kind,
            field: FieldCode::from(field),
            span,
            operator,
            name,
            qualified,
            parent: NodeLink::None,
            first_child: NodeLink::None,
            last_child: NodeLink::None,
            prev_sibling: NodeLink::None,
            next_sibling: NodeLink::None,
        });
        id
    }

    /// Link `child` as the last direct child of `parent` in O(1).
    pub(super) fn attach_child(&mut self, parent: SqlNode, child: SqlNode) {
        let parent_idx = usize::try_from(parent.0).unwrap_or(usize::MAX);
        let child_idx = usize::try_from(child.0).unwrap_or(usize::MAX);
        let Some(prev_last) = self.storage.nodes.get(parent_idx).map(|rec| rec.last_child) else {
            return;
        };
        if let Some(child_rec) = self.storage.nodes.get_mut(child_idx) {
            child_rec.parent = NodeLink::Node(parent);
            child_rec.prev_sibling = prev_last;
            child_rec.next_sibling = NodeLink::None;
        }
        match prev_last {
            NodeLink::None => {
                if let Some(parent_rec) = self.storage.nodes.get_mut(parent_idx) {
                    parent_rec.first_child = NodeLink::Node(child);
                    parent_rec.last_child = NodeLink::Node(child);
                }
            }
            NodeLink::Node(prev_id) => {
                let prev_idx = usize::try_from(prev_id.0).unwrap_or(usize::MAX);
                if let Some(prev_rec) = self.storage.nodes.get_mut(prev_idx) {
                    prev_rec.next_sibling = NodeLink::Node(child);
                }
                if let Some(parent_rec) = self.storage.nodes.get_mut(parent_idx) {
                    parent_rec.last_child = NodeLink::Node(child);
                }
            }
        }
    }

    /// Update the `field` role on an already-allocated node.
    pub(super) fn set_field(&mut self, node: SqlNode, field: Role) {
        let idx = usize::try_from(node.0).unwrap_or(usize::MAX);
        if let Some(rec) = self.storage.nodes.get_mut(idx) {
            rec.field = FieldCode::from(field);
        }
    }

    /// Update the byte span on an already-allocated node.
    pub(super) fn set_span(&mut self, node: SqlNode, span: ByteSpan) {
        let idx = usize::try_from(node.0).unwrap_or(usize::MAX);
        if let Some(rec) = self.storage.nodes.get_mut(idx) {
            rec.span = span;
        }
    }

    /// Read the current byte span of an allocated node.
    pub(super) fn node_span(&self, node: SqlNode) -> ByteSpan {
        self.storage
            .nodes
            .get(usize::try_from(node.0).unwrap_or(usize::MAX))
            .map_or(
                ByteSpan {
                    start: self.bom,
                    end: self.bom,
                },
                |rec| rec.span,
            )
    }

    /// Intern `text` into `self.storage.decoded_text` and return its `DecodedRange`.
    pub(super) fn intern_text(&mut self, text: SqlSlice<'_>) -> DecodedRange {
        if text.0.is_empty() {
            return DecodedRange::Absent;
        }
        let start = schemas::checked_u32(self.storage.decoded_text.0.len());
        self.storage.decoded_text.0.push_str(text.0);
        let end = schemas::checked_u32(self.storage.decoded_text.0.len());
        DecodedRange::Present {
            start: TextBytePos(start),
            end: TextBytePos(end),
        }
    }

    /// Intern a static SQL keyword or canonical label into `self.storage.decoded_text`.
    pub(super) fn intern_label(&mut self, label: SqlLabel) -> DecodedRange {
        self.intern_text(SqlSlice(label.0))
    }

    /// Intern a qualified wildcard (`obj.*`) directly into `decoded_text` without intermediate allocation.
    pub(super) fn intern_qualified_wildcard(&mut self, obj: &ObjectName) -> DecodedRange {
        let start = schemas::checked_u32(self.storage.decoded_text.0.len());
        if write!(self.storage.decoded_text.0, "{obj}{DOT_STAR_SUFFIX}").is_err() {
            return DecodedRange::Absent;
        }
        let end = schemas::checked_u32(self.storage.decoded_text.0.len());
        if start == end {
            DecodedRange::Absent
        } else {
            DecodedRange::Present {
                start: TextBytePos(start),
                end: TextBytePos(end),
            }
        }
    }

    /// Convert a raw `sqlparser::tokenizer::Span` into a `ByteSpan`.
    pub(super) fn raw_span(&self, span: Span) -> ByteSpan {
        schemas::span_to_byte_span(span, &self.storage.line_index, self.source, self.bom)
    }

    /// Return the raw source text slice of a `ByteSpan`.
    pub(super) fn raw_text(&self, span: ByteSpan) -> SqlSlice<'_> {
        let shift = usize::try_from(u32::from(self.bom)).unwrap_or(0_usize);
        let low = usize::try_from(u32::from(span.start))
            .unwrap_or(0_usize)
            .saturating_sub(shift);
        let high = usize::try_from(u32::from(span.end))
            .unwrap_or(0_usize)
            .saturating_sub(shift);
        let mut slice = "";
        if let Some(sub) = self.source.0.get(low..high) {
            slice = sub;
        }
        SqlSlice(slice)
    }

    /// Merge two byte spans, ignoring zero-length empty spans when the peer is non-empty.
    pub(super) fn union_spans(first: ByteSpan, second: ByteSpan) -> ByteSpan {
        if first.end <= first.start {
            return second;
        }
        if second.end <= second.start {
            return first;
        }
        ByteSpan {
            start: first.start.min(second.start),
            end: first.end.max(second.end),
        }
    }

    /// Find the immediately preceding significant lexeme matching `keyword` (ASCII case-insensitive).
    pub(super) fn find_prev_keyword(&self, before: Offset, keyword: SqlLabel) -> SpanLookup {
        self.scan_prev_keyword(before, keyword, TokenLookback(1_usize))
    }

    /// Scan backward across up to `limit` significant lexemes ending at or before `before` for `keyword`.
    pub(super) fn scan_prev_keyword(
        &self,
        before: Offset,
        keyword: SqlLabel,
        limit: TokenLookback,
    ) -> SpanLookup {
        let idx = self
            .storage
            .lexemes
            .partition_point(|lex| lex.span.end <= before);
        let Some(prefix) = self.storage.lexemes.get(..idx) else {
            return SpanLookup::Absent;
        };
        let kw_kind = syntax_types::kind_bits(Kind::Token(SqlToken::Keyword));
        let mut seen = 0_usize;
        for lex in prefix.iter().rev() {
            if lex.significance == TokenSignificance::Trivia {
                continue;
            }
            if lex.kind == kw_kind && self.raw_text(lex.span).0.eq_ignore_ascii_case(keyword.0) {
                return SpanLookup::Found(lex.span);
            }
            seen = seen.saturating_add(1_usize);
            if seen >= limit.0 {
                break;
            }
        }
        SpanLookup::Absent
    }

    /// Find the immediately preceding significant lexeme ending at or before `before` with `kind`.
    pub(super) fn find_prev_token(&self, before: Offset, kind: KindBits) -> SpanLookup {
        let idx = self
            .storage
            .lexemes
            .partition_point(|lex| lex.span.end <= before);
        let Some(prefix) = self.storage.lexemes.get(..idx) else {
            return SpanLookup::Absent;
        };
        for lex in prefix.iter().rev() {
            if lex.significance == TokenSignificance::Trivia {
                continue;
            }
            if lex.kind == kind {
                return SpanLookup::Found(lex.span);
            }
            break;
        }
        SpanLookup::Absent
    }

    /// Find the immediately following significant lexeme starting at or after `after` with `kind`.
    pub(super) fn find_next_token(&self, after: Offset, kind: KindBits) -> SpanLookup {
        let idx = self
            .storage
            .lexemes
            .partition_point(|lex| lex.span.start < after);
        let Some(tail) = self.storage.lexemes.get(idx..) else {
            return SpanLookup::Absent;
        };
        for lex in tail {
            if lex.significance == TokenSignificance::Trivia {
                continue;
            }
            if lex.kind == kind {
                return SpanLookup::Found(lex.span);
            }
            break;
        }
        SpanLookup::Absent
    }

    /// Find the first significant lexeme strictly between `after` and `before` matching `kind`.
    pub(super) fn find_lexeme_between(
        &self,
        after: Offset,
        before: Offset,
        kind: KindBits,
    ) -> LexemeLookup {
        let idx = self
            .storage
            .lexemes
            .partition_point(|lex| lex.span.start < after);
        let Some(tail) = self.storage.lexemes.get(idx..) else {
            return LexemeLookup::Absent;
        };
        for &lex in tail {
            if lex.span.start >= before {
                break;
            }
            if lex.significance == TokenSignificance::Trivia {
                continue;
            }
            if lex.kind == kind {
                return LexemeLookup::Found(lex);
            }
        }
        LexemeLookup::Absent
    }

    /// Expand `span` to wrap immediately surrounding `(` and `)` tokens when present.
    pub(super) fn wrap_parens(&self, inner: ByteSpan) -> ByteSpan {
        let lparen = syntax_types::kind_bits(Kind::Token(SqlToken::LParen));
        let rparen = syntax_types::kind_bits(Kind::Token(SqlToken::RParen));
        let start = match self.find_prev_token(inner.start, lparen) {
            SpanLookup::Found(tok) => tok.start,
            SpanLookup::Absent => inner.start,
        };
        let end = match self.find_next_token(inner.end, rparen) {
            SpanLookup::Found(tok) => tok.end,
            SpanLookup::Absent => inner.end,
        };
        ByteSpan { start, end }
    }

    /// Compute the exact leaf span of an `ObjectName` iteratively without recursive `Spanned::span()`.
    pub(super) fn object_name_span(&self, name: &ObjectName) -> ByteSpan {
        let mut span = ByteSpan {
            start: self.bom,
            end: self.bom,
        };
        for part in &name.0 {
            let part_span = match part {
                ObjectNamePart::Identifier(ident) => self.raw_span(ident.span),
                ObjectNamePart::Function(func) => self.raw_span(func.name.span),
            };
            span = Self::union_spans(span, part_span);
        }
        span
    }

    /// Compute the exact leaf span of a `TableAlias` iteratively without recursive `Spanned::span()`.
    pub(super) fn table_alias_span(&self, alias: &TableAlias) -> ByteSpan {
        let mut span = self.raw_span(alias.name.span);
        for col in &alias.columns {
            span = Self::union_spans(span, self.raw_span(col.name.span));
        }
        if let Some(at) = alias.at.as_ref() {
            span = Self::union_spans(span, self.raw_span(at.span));
        }
        span
    }

    /// Find the immediately following significant lexeme at or after `after` matching `keyword`.
    fn find_next_keyword(&self, after: Offset, keyword: SqlLabel) -> SpanLookup {
        let kw_kind = syntax_types::kind_bits(Kind::Token(SqlToken::Keyword));
        let idx = self
            .storage
            .lexemes
            .partition_point(|lex| lex.span.start < after);
        let Some(tail) = self.storage.lexemes.get(idx..) else {
            return SpanLookup::Absent;
        };
        for lex in tail {
            if lex.significance == TokenSignificance::Trivia {
                continue;
            }
            if lex.kind == kw_kind && self.raw_text(lex.span).0.eq_ignore_ascii_case(keyword.0) {
                return SpanLookup::Found(lex.span);
            }
            break;
        }
        SpanLookup::Absent
    }

    /// Expand `span` across an ordered sequence of immediately following significant keywords.
    pub(super) fn extend_span_keywords(
        &self,
        mut span: ByteSpan,
        keywords: &[SqlLabel],
    ) -> ByteSpan {
        for &kw in keywords {
            match self.find_next_keyword(span.end, kw) {
                SpanLookup::Found(tok_span) => span = Self::union_spans(span, tok_span),
                SpanLookup::Absent => break,
            }
        }
        span
    }

    /// Structurally locate the target-type span and matching closing `)` of `CAST(expr AS type)` without any token cap.
    pub(super) fn find_cast_type_and_rparen(
        &self,
        after_op: Offset,
        has_format: CastFormatPresence,
    ) -> CastTailSpans {
        let lparen = syntax_types::kind_bits(Kind::Token(SqlToken::LParen));
        let rparen = syntax_types::kind_bits(Kind::Token(SqlToken::RParen));
        let kw_kind = syntax_types::kind_bits(Kind::Token(SqlToken::Keyword));
        let idx = self
            .storage
            .lexemes
            .partition_point(|lex| lex.span.start < after_op);
        let Some(tail) = self.storage.lexemes.get(idx..) else {
            return CastTailSpans {
                type_span: SpanLookup::Absent,
                close_paren: SpanLookup::Absent,
            };
        };
        let mut depth = 0_usize;
        let mut type_span = SpanLookup::Absent;
        let mut in_format = Flag::Lowered;
        let mut at_start = Flag::Raised;
        for lex in tail {
            if lex.significance == TokenSignificance::Trivia {
                continue;
            }
            if at_start == Flag::Raised {
                at_start = Flag::Lowered;
                if lex.kind == kw_kind && self.raw_text(lex.span).0.eq_ignore_ascii_case(KW_AS) {
                    continue;
                }
            }
            if lex.kind == lparen {
                depth = depth.saturating_add(1_usize);
            } else if lex.kind == rparen {
                if depth == 0_usize {
                    return CastTailSpans {
                        type_span,
                        close_paren: SpanLookup::Found(lex.span),
                    };
                }
                depth = depth.saturating_sub(1_usize);
            } else if depth == 0_usize
                && has_format == CastFormatPresence::Present
                && lex.kind == kw_kind
                && self.raw_text(lex.span).0.eq_ignore_ascii_case("format")
            {
                in_format = Flag::Raised;
                continue;
            } else {
                // Ordinary target-type token.
            }
            if in_format == Flag::Lowered {
                type_span = match type_span {
                    SpanLookup::Absent => SpanLookup::Found(lex.span),
                    SpanLookup::Found(prev) => SpanLookup::Found(Self::union_spans(prev, lex.span)),
                };
            }
        }
        CastTailSpans {
            type_span,
            close_paren: SpanLookup::Absent,
        }
    }

    /// Structurally locate the full target-type span immediately following `::` in `expr::type`.
    pub(super) fn find_double_colon_type_span(&self, after_colon: Offset) -> SpanLookup {
        let lparen = syntax_types::kind_bits(Kind::Token(SqlToken::LParen));
        let rparen = syntax_types::kind_bits(Kind::Token(SqlToken::RParen));
        let lbrack = syntax_types::kind_bits(Kind::Token(SqlToken::LBracket));
        let rbrack = syntax_types::kind_bits(Kind::Token(SqlToken::RBracket));
        let lt = syntax_types::kind_bits(Kind::Token(SqlToken::Lt));
        let gt = syntax_types::kind_bits(Kind::Token(SqlToken::Gt));
        let period = syntax_types::kind_bits(Kind::Token(SqlToken::Period));
        let kw_kind = syntax_types::kind_bits(Kind::Token(SqlToken::Keyword));
        let idx = self
            .storage
            .lexemes
            .partition_point(|lex| lex.span.start < after_colon);
        let Some(tail) = self.storage.lexemes.get(idx..) else {
            return SpanLookup::Absent;
        };
        let mut iter = tail
            .iter()
            .filter(|lex| lex.significance != TokenSignificance::Trivia);
        let Some(first) = iter.next() else {
            return SpanLookup::Absent;
        };
        let mut span = first.span;
        let mut group_depth = 0_usize;
        let mut expect_member = Flag::Lowered;
        for lex in iter {
            if group_depth > 0_usize {
                span = Self::union_spans(span, lex.span);
                if lex.kind == lparen || lex.kind == lbrack || lex.kind == lt {
                    group_depth = group_depth.saturating_add(1_usize);
                } else if lex.kind == rparen || lex.kind == rbrack || lex.kind == gt {
                    group_depth = group_depth.saturating_sub(1_usize);
                } else {
                    // Inner type argument token.
                }
                continue;
            }
            if expect_member == Flag::Raised {
                span = Self::union_spans(span, lex.span);
                expect_member = Flag::Lowered;
                continue;
            }
            if lex.kind == lparen || lex.kind == lbrack || lex.kind == lt {
                span = Self::union_spans(span, lex.span);
                group_depth = 1_usize;
            } else if lex.kind == period {
                span = Self::union_spans(span, lex.span);
                expect_member = Flag::Raised;
            } else if lex.kind == kw_kind
                && is_sql_type_tail_keyword(self.raw_text(lex.span).0) == Flag::Raised
            {
                span = Self::union_spans(span, lex.span);
            } else {
                break;
            }
        }
        SpanLookup::Found(span)
    }

    /// Structurally locate the closing `)` of the next parenthesized group starting at or after `after`.
    pub(super) fn find_matching_rparen_after(&self, after: Offset) -> SpanLookup {
        let lparen = syntax_types::kind_bits(Kind::Token(SqlToken::LParen));
        let rparen = syntax_types::kind_bits(Kind::Token(SqlToken::RParen));
        let idx = self
            .storage
            .lexemes
            .partition_point(|lex| lex.span.start < after);
        let Some(tail) = self.storage.lexemes.get(idx..) else {
            return SpanLookup::Absent;
        };
        let mut depth = 0_usize;
        for lex in tail {
            if lex.significance == TokenSignificance::Trivia {
                continue;
            }
            if lex.kind == lparen {
                depth = depth.saturating_add(1_usize);
            } else if lex.kind == rparen && depth > 0_usize {
                depth = depth.saturating_sub(1_usize);
                if depth == 0_usize {
                    return SpanLookup::Found(lex.span);
                }
            } else {
                // Token before or inside parenthesized group.
            }
        }
        SpanLookup::Absent
    }

    /// Advance `stmt_cursor` monotonically to the end of a completed statement span.
    pub(super) fn advance_stmt_cursor(&mut self, span: ByteSpan) {
        if span.end > self.stmt_cursor {
            self.stmt_cursor = span.end;
        }
    }

    /// Anchor a statement node's leading prefix keyword or locate a keyword-only statement's span.
    pub(super) fn finish_stmt_prefix(
        &mut self,
        node: SqlNode,
        keyword: SqlLabel,
        lookback: TokenLookback,
    ) {
        let mut span = self.node_span(node);
        if span.end > span.start {
            if let SpanLookup::Found(kw) = self.scan_prev_keyword(span.start, keyword, lookback) {
                span = Self::union_spans(kw, span);
                self.set_span(node, span);
            }
            self.advance_stmt_cursor(span);
            return;
        }
        if let SpanLookup::Found(found) = self.find_next_stmt_span(keyword) {
            self.set_span(node, found);
            self.advance_stmt_cursor(found);
        }
    }

    /// Locate a leaf statement's source span starting at `self.stmt_cursor` up to the next `;`.
    fn find_next_stmt_span(&self, keyword: SqlLabel) -> SpanLookup {
        let kw_kind = syntax_types::kind_bits(Kind::Token(SqlToken::Keyword));
        let semi_kind = syntax_types::kind_bits(Kind::Token(SqlToken::SemiColon));
        let idx = self
            .storage
            .lexemes
            .partition_point(|lex| lex.span.start < self.stmt_cursor);
        let Some(tail) = self.storage.lexemes.get(idx..) else {
            return SpanLookup::Absent;
        };
        let mut start_idx = tail.len();
        for (offset, lex) in tail.iter().enumerate() {
            if lex.significance == TokenSignificance::Trivia || lex.kind == semi_kind {
                continue;
            }
            if lex.kind == kw_kind && self.raw_text(lex.span).0.eq_ignore_ascii_case(keyword.0) {
                start_idx = offset;
                break;
            }
            if start_idx == tail.len() {
                start_idx = offset;
            }
        }
        let Some(first) = tail.get(start_idx) else {
            return SpanLookup::Absent;
        };
        let mut span = first.span;
        if let Some(after_first) = tail.get(start_idx.saturating_add(1_usize)..) {
            for lex in after_first {
                if lex.kind == semi_kind {
                    break;
                }
                if lex.significance == TokenSignificance::Trivia {
                    continue;
                }
                span = Self::union_spans(span, lex.span);
            }
        }
        SpanLookup::Found(span)
    }

    /// Intern the simple tail name and optional full dotted qualified name of an `ObjectName`.
    pub(super) fn intern_object_name(&mut self, name: &ObjectName) -> ObjectNames {
        if let [single] = name.0.as_slice() {
            let simple = single.as_ident().map_or(DecodedRange::Absent, |ident| {
                self.intern_text(SqlSlice(ident.value.as_str()))
            });
            return ObjectNames {
                simple,
                qualified: DecodedRange::Absent,
            };
        }
        let parts: Vec<&str> = name
            .0
            .iter()
            .filter_map(|part| part.as_ident().map(|ident| ident.value.as_str()))
            .collect();
        let tail = parts.last().copied().unwrap_or_default();
        let simple = self.intern_text(SqlSlice(tail));
        let qualified = if parts.len() > 1_usize {
            let joined = parts.join(DOT_SEP);
            self.intern_text(SqlSlice(joined.as_str()))
        } else {
            DecodedRange::Absent
        };
        ObjectNames { simple, qualified }
    }
}
