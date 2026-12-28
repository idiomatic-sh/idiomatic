//! Single canonical per-file CSR token index helpers for `ruff_tree`.

use super::super::constants::TOKEN_CSR_SOFT_CAP;
use super::super::schemas;
use super::super::types::{
    AnnotationOrigin, KnownEmit, MaskedTokenSpan, PyNode, StringContext, TokenScratch,
};
use super::children;
use super::children_expr::ChildEmit;
use crate::domain::labels::types::Field;
use ruff_python_ast::token::{Token as RuffToken, TokenKind};
use ruff_python_ast::{AnyNodeRef, Expr, Identifier};
use ruff_text_size::Ranged as _;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SyntaxToken, TokenSignificance};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};

/// Outcome of checking whether a `KindMask` selects exactly one token kind `< 256`.
#[derive(Clone, Copy)]
enum SingleKind {
    /// Mask is empty, selects multiple kinds, or exceeds the 256-entry CSR table.
    Absent,
    /// Mask selects exactly one kind ordinal `< 256`.
    One(usize),
}

/// Zero-alloc span sink wired directly into `children::emit_children`.
struct ChildSpanSink<'a> {
    /// Collected direct child byte spans.
    child_spans: &'a mut Vec<ByteSpan>,
    /// Start offset of the previously pushed child span to detect out-of-order emissions.
    prev_start: u32,
    /// Raised while all collected child spans are monotonically non-decreasing.
    sorted: Flag,
}

impl ChildSpanSink<'_> {
    /// Record one direct child `TextRange` when non-empty and track monotonicity.
    #[inline]
    fn push_range(&mut self, range: ruff_text_size::TextRange) {
        let lo = range.start().to_u32();
        let hi = range.end().to_u32();
        if lo < hi {
            if lo < self.prev_start {
                self.sorted = Flag::Lowered;
            }
            self.prev_start = lo;
            self.child_spans.push(ByteSpan {
                start: Offset::from(lo),
                end: Offset::from(hi),
            });
        }
    }
}

impl<'ast> ChildEmit<'ast> for ChildSpanSink<'_> {
    #[inline]
    fn emit(
        &mut self,
        _: AnyNodeRef<'ast>,
        _: StringContext,
        _: AnnotationOrigin,
        ast: AnyNodeRef<'ast>,
        _: Field,
    ) {
        self.push_range(ast.range());
    }

    #[inline]
    fn emit_known(&mut self, child: KnownEmit<'ast>) {
        self.push_range(child.ast.range());
    }

    #[inline]
    fn emit_ident(
        &mut self,
        _: AnyNodeRef<'ast>,
        _: StringContext,
        _: AnnotationOrigin,
        ident: &'ast Identifier,
        _: Field,
    ) {
        self.push_range(ident.range);
    }

    #[inline]
    fn emit_expr(
        &mut self,
        _: AnyNodeRef<'ast>,
        _: StringContext,
        _: AnnotationOrigin,
        expr: &'ast Expr,
        _: Field,
    ) {
        let range = match expr {
            Expr::Name(node) => node.range,
            Expr::Attribute(node) => node.range,
            Expr::Subscript(node) => node.range,
            Expr::StringLiteral(node) => node.range,
            Expr::NumberLiteral(node) => node.range,
            Expr::BooleanLiteral(node) => node.range,
            Expr::NoneLiteral(node) => node.range,
            Expr::BinOp(node) => node.range,
            Expr::Compare(node) => node.range,
            Expr::Tuple(node) => node.range,
            Expr::List(node) => node.range,
            Expr::Dict(node) => node.range,
            Expr::UnaryOp(node) => node.range,
            Expr::BoolOp(node) => node.range,
            Expr::Call(node) => node.range(),
            other @ (Expr::Named(_)
            | Expr::Lambda(_)
            | Expr::If(_)
            | Expr::Set(_)
            | Expr::ListComp(_)
            | Expr::SetComp(_)
            | Expr::DictComp(_)
            | Expr::Generator(_)
            | Expr::Await(_)
            | Expr::Yield(_)
            | Expr::YieldFrom(_)
            | Expr::FString(_)
            | Expr::TString(_)
            | Expr::BytesLiteral(_)
            | Expr::EllipsisLiteral(_)
            | Expr::Starred(_)
            | Expr::Slice(_)
            | Expr::IpyEscapeCommand(_)) => other.range(),
        };
        self.push_range(range);
    }
}

/// Populate `child_spans` with sorted non-empty direct child spans of `parent`.
pub(super) fn collect_child_spans(parent: PyNode<'_>, child_spans: &mut Vec<ByteSpan>) {
    child_spans.clear();
    if schemas::is_leaf(parent.ast) == Flag::Raised {
        return;
    }
    let mut sink = ChildSpanSink {
        child_spans,
        prev_start: 0,
        sorted: Flag::Raised,
    };
    children::emit_children(parent, &mut sink);
    if sink.sorted == Flag::Lowered && sink.child_spans.len() > 1 {
        sink.child_spans
            .sort_unstable_by_key(|child_span| u32::from(child_span.start));
    }
}

/// Return the sole kind index (`< 256`) when `mask` selects exactly one kind bit.
#[inline]
fn single_kind_of_mask(mask: KindMask) -> SingleKind {
    let words = mask.as_ref();
    let mut found = SingleKind::Absent;
    for (wi, &word) in words.iter().enumerate() {
        if word == 0 {
            continue;
        }
        if matches!(found, SingleKind::One(_)) || word.count_ones() != 1 {
            return SingleKind::Absent;
        }
        let Ok(bit) = usize::try_from(word.trailing_zeros()) else {
            return SingleKind::Absent;
        };
        let kind_idx = (wi << 6_usize) | bit;
        if kind_idx >= 256 {
            return SingleKind::Absent;
        }
        found = SingleKind::One(kind_idx);
    }
    found
}

/// Cohesive mutating wrapper over [`TokenScratch`] for lazy CSR construction and range queries.
struct CsrIndex<'a>(&'a mut TokenScratch);

impl CsrIndex<'_> {
    /// Build the single canonical per-kind CSR token index once lazily on first masked query.
    fn ensure_built(&mut self, tokens: &[RuffToken]) {
        if !self.0.csr_offsets.is_empty() {
            return;
        }
        let mut counts = [0_u32; 256];
        let mut total = 0_usize;
        for tok in tokens {
            let bits = usize::from(u16::from(schemas::token_kind_bits(tok.kind())));
            if let Some(slot) = counts.get_mut(bits) {
                *slot += 1;
                total += 1;
            }
        }
        debug_assert!(self.0.csr_offsets.is_empty(), "CSR offsets built once");
        self.0.csr_offsets.resize(257, 0);
        let mut acc = 0_u32;
        for (idx, count) in counts.iter().enumerate() {
            if let Some(slot) = self.0.csr_offsets.get_mut(idx) {
                *slot = acc;
            }
            acc += *count;
        }
        if let Some(last) = self.0.csr_offsets.get_mut(256) {
            *last = acc;
        }
        let mut cursors = [0_u32; 256];
        if let Some(prefix) = self.0.csr_offsets.get(..256) {
            cursors.copy_from_slice(prefix);
        }
        self.0.csr_spans.clear();
        if self.0.csr_spans.capacity() > TOKEN_CSR_SOFT_CAP {
            self.0.csr_spans.shrink_to(TOKEN_CSR_SOFT_CAP);
        }
        self.0.csr_spans.resize(
            total,
            MaskedTokenSpan {
                start: 0,
                end: 0,
                kind: KindBits(0),
                is_trivia: Flag::Lowered,
            },
        );
        for tok in tokens {
            let kind = tok.kind();
            let bits = schemas::token_kind_bits(kind);
            let kind_idx = usize::from(u16::from(bits));
            if let Some(cursor) = cursors.get_mut(kind_idx)
                && let Ok(pos) = usize::try_from(*cursor)
            {
                *cursor += 1;
                let range = tok.range();
                let is_trivia = if matches!(kind, TokenKind::Comment | TokenKind::NonLogicalNewline)
                {
                    Flag::Raised
                } else {
                    Flag::Lowered
                };
                if let Some(slot) = self.0.csr_spans.get_mut(pos) {
                    *slot = MaskedTokenSpan {
                        start: range.start().to_u32(),
                        end: range.end().to_u32(),
                        kind: bits,
                        is_trivia,
                    };
                }
            }
        }
    }

    /// Append CSR spans for all set kind bits in one 64-bit mask word and return contributing kinds.
    fn collect_word(&mut self, word_idx: usize, word_init: u64, start: u32, end: u32) -> usize {
        let mut contributing = 0_usize;
        let mut word = word_init;
        while word != 0 {
            let Ok(bit) = usize::try_from(word.trailing_zeros()) else {
                break;
            };
            word &= word - 1;
            let kind_idx = (word_idx << 6_usize) | bit;
            if kind_idx >= 256 {
                break;
            }
            contributing += self.append_kind_range(kind_idx, start, end);
        }
        contributing
    }

    /// Append all CSR spans of `kind_idx` within `start..=end` into `merged_spans`, returning `1` if any matched.
    fn append_kind_range(&mut self, kind_idx: usize, start: u32, end: u32) -> usize {
        let lo = self
            .0
            .csr_offsets
            .get(kind_idx)
            .copied()
            .and_then(|off| usize::try_from(off).ok())
            .unwrap_or(0);
        let hi = self
            .0
            .csr_offsets
            .get(kind_idx + 1)
            .copied()
            .and_then(|off| usize::try_from(off).ok())
            .unwrap_or(lo);
        if lo == hi {
            return 0;
        }
        let slice = match self.0.csr_spans.get(lo..hi) {
            Some(spans) => spans,
            None => &[],
        };
        let first = slice.partition_point(|entry| entry.start < start);
        let tail = match slice.get(first..) {
            Some(spans) => spans,
            None => &[],
        };
        let before = self.0.merged_spans.len();
        for &entry in tail {
            if entry.start > end || (entry.start == end && entry.end > end) {
                break;
            }
            if entry.end > end {
                continue;
            }
            self.0.merged_spans.push(entry);
        }
        usize::from(self.0.merged_spans.len() > before)
    }
}

/// Backing slice inside `TokenScratch` prepared from the canonical CSR index for `start..end`.
pub(super) enum PreparedRange {
    /// Contiguous subslice `lo..hi` directly inside `TokenScratch::csr_spans`.
    Csr(core::ops::Range<usize>),
    /// Sorted merged spans inside `TokenScratch::merged_spans`.
    Merged,
}

/// Locate the sorted `MaskedTokenSpan` slice within `start..end` matching `mask` from the single CSR.
pub(super) fn prepare_span_range(
    tokens: &[RuffToken],
    start: u32,
    end: u32,
    mask: KindMask,
    scratch: &mut TokenScratch,
) -> PreparedRange {
    let mut index = CsrIndex(scratch);
    index.ensure_built(tokens);
    if let SingleKind::One(kind_idx) = single_kind_of_mask(mask) {
        let lo = index
            .0
            .csr_offsets
            .get(kind_idx)
            .copied()
            .and_then(|off| usize::try_from(off).ok())
            .unwrap_or(0);
        let hi = index
            .0
            .csr_offsets
            .get(kind_idx + 1)
            .copied()
            .and_then(|off| usize::try_from(off).ok())
            .unwrap_or(lo);
        let slice = match index.0.csr_spans.get(lo..hi) {
            Some(spans) => spans,
            None => &[],
        };
        let first = lo + slice.partition_point(|entry| entry.start < start);
        return PreparedRange::Csr(first..hi);
    }
    index.0.merged_spans.clear();
    let mut contributing_kinds = 0_usize;
    for (wi, &word_init) in mask.as_ref().iter().enumerate() {
        contributing_kinds += index.collect_word(wi, word_init, start, end);
    }
    if contributing_kinds > 1 {
        index
            .0
            .merged_spans
            .sort_unstable_by_key(|entry| (entry.start, entry.end));
    }
    PreparedRange::Merged
}

/// Borrow the prepared `MaskedTokenSpan` slice from `scratch`.
#[inline]
pub(super) fn borrow_prepared<'a>(
    scratch: &'a TokenScratch,
    prepared: &PreparedRange,
) -> &'a [MaskedTokenSpan] {
    match prepared {
        PreparedRange::Csr(range) => match scratch.csr_spans.get(range.clone()) {
            Some(spans) => spans,
            None => &[],
        },
        PreparedRange::Merged => scratch.merged_spans.as_slice(),
    }
}

/// Bundled scratch + output buffers for sparse masked node token emission.
pub(super) struct SparseTokenSink<'a> {
    /// Reusable per-file CSR and child-span scratch buffers.
    pub(super) scratch: &'a mut TokenScratch,
    /// Destination token buffer.
    pub(super) out: &'a mut Vec<SyntaxToken>,
}

impl SparseTokenSink<'_> {
    /// Append direct lexical tokens matching `mask` using the canonical CSR index (zero history dependence).
    pub(super) fn push_masked_tokens(
        &mut self,
        parent: PyNode<'_>,
        tokens: &[RuffToken],
        start: u32,
        end: u32,
        mask: KindMask,
    ) {
        let prepared = prepare_span_range(tokens, start, end, mask, self.scratch);
        let indices = borrow_prepared(self.scratch, &prepared);
        let Some(&first) = indices.first() else {
            return;
        };
        if first.start > end || (first.start == end && first.end > end) {
            return;
        }
        collect_child_spans(parent, &mut self.scratch.child_spans);
        let span_indices = borrow_prepared(self.scratch, &prepared);
        let mut child_idx = 0_usize;
        let mut pos = 0_usize;
        while let Some(&entry) = span_indices.get(pos) {
            let tok_start = entry.start;
            let tok_end = entry.end;
            if tok_start > end || (tok_start == end && tok_end > end) {
                break;
            }
            if tok_end > end {
                pos += 1;
                continue;
            }
            if let Some(&child_span) = self.scratch.child_spans.get(child_idx) {
                let child_end = u32::from(child_span.end);
                if child_end <= tok_start {
                    child_idx += 1;
                    continue;
                }
                if tok_start >= u32::from(child_span.start) && tok_end <= child_end {
                    let advance = match span_indices.get(pos + 1..) {
                        Some(tail) => tail.partition_point(|next| next.start < child_end),
                        None => 0,
                    };
                    pos += 1 + advance;
                    continue;
                }
            }
            pos += 1;
            self.out.push(SyntaxToken {
                kind: entry.kind,
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: Offset::from(tok_start),
                    end: Offset::from(tok_end),
                },
                significance: if entry.is_trivia == Flag::Raised {
                    TokenSignificance::Trivia
                } else {
                    TokenSignificance::Significant
                },
            });
        }
    }
}
