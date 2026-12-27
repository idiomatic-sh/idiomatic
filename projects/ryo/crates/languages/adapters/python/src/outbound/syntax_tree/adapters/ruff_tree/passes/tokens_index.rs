//! Single canonical per-file CSR token index helpers for `ruff_tree`.

use super::super::schemas;
use super::super::types::{AnnotationOrigin, MaskedTokenSpan, PyNode, StringContext, TokenScratch};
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
        let range = ast.range();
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

    #[inline]
    fn emit_ident(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        ident: &'ast Identifier,
        field: Field,
    ) {
        self.emit(
            parent_ast,
            child_strings,
            origin,
            AnyNodeRef::Identifier(ident),
            field,
        );
    }

    #[inline]
    fn emit_expr(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        expr: &'ast Expr,
        field: Field,
    ) {
        self.emit(
            parent_ast,
            child_strings,
            origin,
            AnyNodeRef::from(expr),
            field,
        );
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

/// Build the single canonical per-kind CSR token index once lazily on first masked query.
fn ensure_csr(tokens: &[RuffToken], scratch: &mut TokenScratch) {
    if !scratch.csr_offsets.is_empty() {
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
    scratch.csr_offsets.clear();
    scratch.csr_offsets.resize(257, 0);
    let mut acc = 0_u32;
    for (idx, count) in counts.iter().enumerate() {
        if let Some(slot) = scratch.csr_offsets.get_mut(idx) {
            *slot = acc;
        }
        acc += *count;
    }
    if let Some(last) = scratch.csr_offsets.get_mut(256) {
        *last = acc;
    }
    let mut cursors = [0_u32; 256];
    if let Some(prefix) = scratch.csr_offsets.get(..256) {
        cursors.copy_from_slice(prefix);
    }
    scratch.csr_spans.clear();
    scratch.csr_spans.resize(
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
            let is_trivia = if matches!(kind, TokenKind::Comment | TokenKind::NonLogicalNewline) {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            if let Some(slot) = scratch.csr_spans.get_mut(pos) {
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
    ensure_csr(tokens, scratch);
    if let SingleKind::One(kind_idx) = single_kind_of_mask(mask) {
        let lo = scratch
            .csr_offsets
            .get(kind_idx)
            .copied()
            .and_then(|off| usize::try_from(off).ok())
            .unwrap_or(0);
        let hi = scratch
            .csr_offsets
            .get(kind_idx + 1)
            .copied()
            .and_then(|off| usize::try_from(off).ok())
            .unwrap_or(lo);
        let slice = scratch.csr_spans.get(lo..hi).unwrap_or_default();
        let first = lo + slice.partition_point(|entry| entry.start < start);
        return PreparedRange::Csr(first..hi);
    }
    scratch.merged_spans.clear();
    let mut contributing_kinds = 0_usize;
    for (wi, &word_init) in mask.as_ref().iter().enumerate() {
        contributing_kinds += collect_csr_word(wi, word_init, start, end, scratch);
    }
    if contributing_kinds > 1 {
        scratch
            .merged_spans
            .sort_unstable_by_key(|entry| (entry.start, entry.end));
    }
    PreparedRange::Merged
}

/// Append CSR spans for all set kind bits in one 64-bit mask word and return the count of contributing kinds.
fn collect_csr_word(
    word_idx: usize,
    word_init: u64,
    start: u32,
    end: u32,
    scratch: &mut TokenScratch,
) -> usize {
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
        contributing += append_csr_kind_range(kind_idx, start, end, scratch);
    }
    contributing
}

/// Append all CSR spans of `kind_idx` within `start..=end` into `scratch.merged_spans`, returning `1` if any matched.
fn append_csr_kind_range(
    kind_idx: usize,
    start: u32,
    end: u32,
    scratch: &mut TokenScratch,
) -> usize {
    let lo = scratch
        .csr_offsets
        .get(kind_idx)
        .copied()
        .and_then(|off| usize::try_from(off).ok())
        .unwrap_or(0);
    let hi = scratch
        .csr_offsets
        .get(kind_idx + 1)
        .copied()
        .and_then(|off| usize::try_from(off).ok())
        .unwrap_or(lo);
    if lo == hi {
        return 0;
    }
    let slice = scratch.csr_spans.get(lo..hi).unwrap_or_default();
    let first = slice.partition_point(|entry| entry.start < start);
    let before = scratch.merged_spans.len();
    for &entry in slice.get(first..).unwrap_or_default() {
        if entry.start > end || (entry.start == end && entry.end > end) {
            break;
        }
        if entry.end > end {
            continue;
        }
        scratch.merged_spans.push(entry);
    }
    usize::from(scratch.merged_spans.len() > before)
}

/// Borrow the prepared `MaskedTokenSpan` slice from `scratch`.
#[inline]
pub(super) fn borrow_prepared<'a>(
    scratch: &'a TokenScratch,
    prepared: &PreparedRange,
) -> &'a [MaskedTokenSpan] {
    match prepared {
        PreparedRange::Csr(range) => scratch.csr_spans.get(range.clone()).unwrap_or_default(),
        PreparedRange::Merged => scratch.merged_spans.as_slice(),
    }
}

/// Advance `child_idx` across all direct children that end at or before `tok_start`.
fn advance_child_cursor(child_spans: &[ByteSpan], child_idx: &mut usize, tok_start: u32) {
    while let Some(&child_span) = child_spans.get(*child_idx) {
        if u32::from(child_span.end) <= tok_start {
            *child_idx += 1;
        } else {
            break;
        }
    }
}

/// Append direct lexical tokens matching `mask` using the canonical CSR index (zero history dependence).
pub(super) fn push_sparse_masked_tokens(
    parent: PyNode<'_>,
    tokens: &[RuffToken],
    start: u32,
    end: u32,
    mask: KindMask,
    scratch: &mut TokenScratch,
    out: &mut Vec<SyntaxToken>,
) {
    let prepared = prepare_span_range(tokens, start, end, mask, scratch);
    let indices = borrow_prepared(scratch, &prepared);
    let Some(&first) = indices.first() else {
        return;
    };
    if first.start > end || (first.start == end && first.end > end) {
        return;
    }
    collect_child_spans(parent, &mut scratch.child_spans);
    let span_indices = borrow_prepared(scratch, &prepared);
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
        advance_child_cursor(&scratch.child_spans, &mut child_idx, tok_start);
        if let Some(&child_span) = scratch.child_spans.get(child_idx)
            && tok_start >= u32::from(child_span.start)
            && tok_end <= u32::from(child_span.end)
        {
            let child_end = u32::from(child_span.end);
            pos += 1 + span_indices
                .get(pos + 1..)
                .unwrap_or_default()
                .partition_point(|next| next.start < child_end);
            continue;
        }
        pos += 1;
        out.push(SyntaxToken {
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
