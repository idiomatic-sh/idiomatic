//! Single canonical per-file CSR token index helpers for `ruff_tree`.

use super::super::constants::TOKEN_CSR_SOFT_CAP;
use super::super::schemas;
use super::super::types::{CsrOffset, MaskedTokenSpan, PyNode, SourceText, TokenScratch};
use super::children;
use super::children_expr::ChildSink;
use ruff_python_ast::token::{Token as RuffToken, TokenKind};
use ruff_text_size::Ranged as _;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SyntaxToken, TokenSignificance};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};

/// Byte index inside a source buffer during logical-line scanning.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
struct BytePos(usize);

/// Cursor into a parsed token slice during logical-line scanning.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct LineTokIdx(usize);

/// Nesting depth inside an open f-string or t-string during logical-line scanning.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct InterpDepth(usize);

/// Closed optional byte position of the first quote character on the active physical line.
#[derive(Clone, Copy)]
enum OptBytePos {
    /// No quote character seen on the current physical line segment.
    None,
    /// Earliest quote byte offset on the current physical line segment.
    Some(BytePos),
}

/// Ordinal into the 256-bucket per-kind CSR table.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct KindSlotIdx(usize);

/// Element position inside `TokenScratch::csr_spans`.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct CsrPos(usize);

/// Word ordinal inside a `KindMask` slice.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct MaskWordIdx(usize);

/// Raw 64-bit word from a `KindMask`.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct MaskWordBits(u64);

/// Count of distinct token kinds contributing spans to `TokenScratch::merged_spans`.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct KindHitCount(usize);

/// Contiguous element range `start..end` directly inside `TokenScratch::csr_spans`.
#[derive(Clone, Copy)]
pub(super) struct CsrSpanRange {
    /// Inclusive starting index in `TokenScratch::csr_spans`.
    start: CsrPos,
    /// Exclusive ending index in `TokenScratch::csr_spans`.
    end: CsrPos,
}

/// Outcome of checking whether a `KindMask` selects exactly one token kind `< 256`.
#[derive(Clone, Copy)]
enum SingleKind {
    /// Mask is empty, selects multiple kinds, or exceeds the 256-entry CSR table.
    Absent,
    /// Mask selects exactly one kind ordinal `< 256`.
    One(KindSlotIdx),
}

/// Populate `child_spans` with sorted non-empty direct child spans of `parent`.
pub(super) fn collect_child_spans(parent: PyNode<'_>, child_spans: &mut Vec<ByteSpan>) {
    child_spans.clear();
    if schemas::is_leaf(parent.ast) == Flag::Raised {
        return;
    }
    let mut sink = ChildSink::Spans {
        child_spans,
        prev_start: Offset::from(0_u32),
        sorted: Flag::Raised,
    };
    children::emit_children(parent, &mut sink);
    if let ChildSink::Spans {
        child_spans: collected,
        sorted: Flag::Lowered,
        ..
    } = sink
        && collected.len() > 1_usize
    {
        collected.sort_unstable_by_key(|child_span| u32::from(child_span.start));
    }
}

/// Return the sole kind index (`< 256`) when `mask` selects exactly one kind bit.
#[inline]
fn single_kind_of_mask(mask: KindMask) -> SingleKind {
    let words = mask.as_ref();
    let mut found = SingleKind::Absent;
    for (wi, &word) in words.iter().enumerate() {
        if word == 0_u64 {
            continue;
        }
        if matches!(found, SingleKind::One(_)) || word.count_ones() != 1_u32 {
            return SingleKind::Absent;
        }
        let Ok(bit) = usize::try_from(word.trailing_zeros()) else {
            return SingleKind::Absent;
        };
        let kind_idx = (wi << 6_usize) | bit;
        if kind_idx >= 256_usize {
            return SingleKind::Absent;
        }
        found = SingleKind::One(KindSlotIdx(kind_idx));
    }
    found
}

/// Cohesive CSR query state binding reusable [`TokenScratch`] with the target byte span.
struct CsrQuery<'a> {
    /// Reusable per-file CSR and merge scratch buffers.
    scratch: &'a mut TokenScratch,
    /// Target byte span being queried.
    span: ByteSpan,
}

impl CsrQuery<'_> {
    /// Build the single canonical per-kind CSR token index once lazily on first masked query.
    fn ensure_built(&mut self, tokens: &[RuffToken]) {
        if !self.scratch.csr_offsets.is_empty() {
            return;
        }
        let mut counts = [0_u32; 256];
        let mut total = 0_usize;
        for tok in tokens {
            let bits = usize::from(u16::from(schemas::token_kind_bits(tok.kind())));
            if let Some(slot) = counts.get_mut(bits) {
                *slot += 1_u32;
                total += 1_usize;
            }
        }
        debug_assert!(
            self.scratch.csr_offsets.is_empty(),
            "CSR offsets built once"
        );
        self.scratch.csr_offsets.resize(257_usize, CsrOffset(0_u32));
        let mut acc = 0_u32;
        for (idx, count) in counts.iter().enumerate() {
            if let Some(slot) = self.scratch.csr_offsets.get_mut(idx) {
                *slot = CsrOffset(acc);
            }
            acc += *count;
        }
        if let Some(last) = self.scratch.csr_offsets.get_mut(256_usize) {
            *last = CsrOffset(acc);
        }
        let mut cursors = [0_u32; 256];
        if let Some(prefix) = self.scratch.csr_offsets.get(..256_usize) {
            for (dst, src) in cursors.iter_mut().zip(prefix.iter()) {
                *dst = src.0;
            }
        }
        self.scratch.csr_spans.clear();
        if self.scratch.csr_spans.capacity() > TOKEN_CSR_SOFT_CAP {
            self.scratch.csr_spans.shrink_to(TOKEN_CSR_SOFT_CAP);
        }
        self.scratch.csr_spans.resize(
            total,
            MaskedTokenSpan {
                start: Offset::from(0_u32),
                end: Offset::from(0_u32),
                kind: KindBits(0_u16),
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
                *cursor += 1_u32;
                let range = tok.range();
                let is_trivia = if matches!(kind, TokenKind::Comment | TokenKind::NonLogicalNewline)
                {
                    Flag::Raised
                } else {
                    Flag::Lowered
                };
                if let Some(slot) = self.scratch.csr_spans.get_mut(pos) {
                    *slot = MaskedTokenSpan {
                        start: Offset::from(range.start().to_u32()),
                        end: Offset::from(range.end().to_u32()),
                        kind: bits,
                        is_trivia,
                    };
                }
            }
        }
    }

    /// Append CSR spans for all set kind bits in one 64-bit mask word and return contributing kinds.
    fn collect_word(&mut self, word_idx: MaskWordIdx, word_init: MaskWordBits) -> KindHitCount {
        let mut contributing = 0_usize;
        let mut word = word_init.0;
        while word != 0_u64 {
            let Ok(bit) = usize::try_from(word.trailing_zeros()) else {
                break;
            };
            word &= word - 1_u64;
            let kind_idx = (word_idx.0 << 6_usize) | bit;
            if kind_idx >= 256_usize {
                break;
            }
            contributing += self.append_kind_range(KindSlotIdx(kind_idx)).0;
        }
        KindHitCount(contributing)
    }

    /// Append all CSR spans of `kind_idx` within `self.span` into `merged_spans`, returning `1` if any matched.
    fn append_kind_range(&mut self, kind_idx: KindSlotIdx) -> KindHitCount {
        let lo = match self.scratch.csr_offsets.get(kind_idx.0) {
            Some(&CsrOffset(raw)) => match usize::try_from(raw) {
                Ok(val) => val,
                Err(_) => 0_usize,
            },
            None => 0_usize,
        };
        let hi = match self.scratch.csr_offsets.get(kind_idx.0 + 1_usize) {
            Some(&CsrOffset(raw)) => match usize::try_from(raw) {
                Ok(val) => val,
                Err(_) => lo,
            },
            None => lo,
        };
        if lo == hi {
            return KindHitCount(0_usize);
        }
        let slice = match self.scratch.csr_spans.get(lo..hi) {
            Some(spans) => spans,
            None => &[],
        };
        let start = self.span.start;
        let end = self.span.end;
        let first = slice.partition_point(|entry| entry.start < start);
        let tail = match slice.get(first..) {
            Some(spans) => spans,
            None => &[],
        };
        let before = self.scratch.merged_spans.len();
        for &entry in tail {
            if entry.start > end || (entry.start == end && entry.end > end) {
                break;
            }
            if entry.end > end {
                continue;
            }
            self.scratch.merged_spans.push(entry);
        }
        KindHitCount(usize::from(self.scratch.merged_spans.len() > before))
    }
}

/// Backing slice inside `TokenScratch` prepared from the canonical CSR index for one byte span.
pub(super) enum PreparedRange {
    /// Contiguous subslice `start..end` directly inside `TokenScratch::csr_spans`.
    Csr(CsrSpanRange),
    /// Sorted merged spans inside `TokenScratch::merged_spans`.
    Merged,
}

/// Locate the sorted `MaskedTokenSpan` slice within `span` matching `mask` from the single CSR.
pub(super) fn prepare_span_range(
    tokens: &[RuffToken],
    span: ByteSpan,
    mask: KindMask,
    scratch: &mut TokenScratch,
) -> PreparedRange {
    let mut query = CsrQuery { scratch, span };
    query.ensure_built(tokens);
    if let SingleKind::One(kind_idx) = single_kind_of_mask(mask) {
        let lo = match query.scratch.csr_offsets.get(kind_idx.0) {
            Some(&CsrOffset(raw)) => match usize::try_from(raw) {
                Ok(val) => val,
                Err(_) => 0_usize,
            },
            None => 0_usize,
        };
        let hi = match query.scratch.csr_offsets.get(kind_idx.0 + 1_usize) {
            Some(&CsrOffset(raw)) => match usize::try_from(raw) {
                Ok(val) => val,
                Err(_) => lo,
            },
            None => lo,
        };
        let slice = match query.scratch.csr_spans.get(lo..hi) {
            Some(spans) => spans,
            None => &[],
        };
        let first = lo + slice.partition_point(|entry| entry.start < span.start);
        return PreparedRange::Csr(CsrSpanRange {
            start: CsrPos(first),
            end: CsrPos(hi),
        });
    }
    query.scratch.merged_spans.clear();
    let mut contributing_kinds = 0_usize;
    for (wi, &word_init) in mask.as_ref().iter().enumerate() {
        contributing_kinds += query
            .collect_word(MaskWordIdx(wi), MaskWordBits(word_init))
            .0;
    }
    if contributing_kinds > 1_usize {
        query
            .scratch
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
        PreparedRange::Csr(range) => match scratch.csr_spans.get(range.start.0..range.end.0) {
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
        span: ByteSpan,
        mask: KindMask,
    ) {
        let prepared = prepare_span_range(tokens, span, mask, self.scratch);
        let indices = borrow_prepared(self.scratch, &prepared);
        let Some(&first) = indices.first() else {
            return;
        };
        let end = span.end;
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
                pos += 1_usize;
                continue;
            }
            if let Some(&child_span) = self.scratch.child_spans.get(child_idx) {
                let child_end = child_span.end;
                if child_end <= tok_start {
                    child_idx += 1_usize;
                    continue;
                }
                if tok_start >= child_span.start && tok_end <= child_end {
                    let advance = match span_indices.get(pos + 1_usize..) {
                        Some(tail) => tail.partition_point(|next| next.start < child_end),
                        None => 0_usize,
                    };
                    pos += 1_usize + advance;
                    continue;
                }
            }
            pos += 1_usize;
            self.out.push(SyntaxToken {
                kind: entry.kind,
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: tok_start,
                    end: tok_end,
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

/// Convert a byte index to a saturated [`Offset`].
#[inline]
fn byte_pos_to_offset(pos: BytePos) -> Offset {
    match u32::try_from(pos.0) {
        Ok(raw) => Offset::from(raw),
        Err(_) => Offset::from(u32::MAX),
    }
}

/// Closed outcome of checking whether the token at `line_end` extends past the physical line.
enum LineEndProbe {
    /// Physical `line_end` has no spanning multiline string, f-string, or t-string.
    Physical,
    /// A single multiline `String` token extends directly to this byte offset.
    DirectExtend(BytePos),
    /// A quote-bearing line or spanning interpolated string requires scanning tokens from `pos`.
    ScanFromPos,
}

/// Classify multiline-string extension in O(1) using the pre-recorded `first_quote` on `pos..line_end`.
#[inline]
fn classify_line_end_token(
    tokens: &[RuffToken],
    line_end: BytePos,
    end_idx: LineTokIdx,
    first_quote: OptBytePos,
) -> LineEndProbe {
    let Some(tok) = tokens.get(end_idx.0) else {
        return LineEndProbe::Physical;
    };
    let kind = tok.kind();
    let start = BytePos(tok.start().to_usize());
    if kind == TokenKind::Newline && start == line_end {
        LineEndProbe::Physical
    } else if kind == TokenKind::String && start <= line_end {
        match first_quote {
            OptBytePos::Some(q) if q < start => LineEndProbe::ScanFromPos,
            OptBytePos::None | OptBytePos::Some(_) => {
                LineEndProbe::DirectExtend(BytePos(tok.end().to_usize()))
            }
        }
    } else if (kind == TokenKind::NonLogicalNewline && start == line_end) || start > line_end {
        match first_quote {
            OptBytePos::Some(_) => LineEndProbe::ScanFromPos,
            OptBytePos::None => LineEndProbe::Physical,
        }
    } else {
        LineEndProbe::ScanFromPos
    }
}

/// Compute the byte index immediately following an escaped line ending at `line_end`.
#[inline]
fn next_continued_line(source: SourceText<'_>, line_end: BytePos, len: BytePos) -> OptBytePos {
    if line_end >= len {
        return OptBytePos::None;
    }
    let bytes = source.0.as_bytes();
    let next = if bytes.get(line_end.0) == Some(&b'\r')
        && bytes.get(line_end.0 + 1_usize) == Some(&b'\n')
    {
        BytePos(line_end.0 + 2_usize)
    } else {
        BytePos(line_end.0 + 1_usize)
    };
    if next <= len {
        OptBytePos::Some(next)
    } else {
        OptBytePos::None
    }
}

/// Active state of [`LineScanPhase::FindLineEnd`].
#[derive(Clone, Copy)]
struct FindLineState {
    /// Start byte index of the current physical line segment.
    pos: BytePos,
    /// Current byte cursor scanning toward the next `\n` or `\r`.
    cursor: BytePos,
    /// Earliest `'` or `"` byte seen in `pos..cursor`.
    first_quote: OptBytePos,
    /// Raised when the last non-horizontal-whitespace byte in `pos..cursor` was `b'\\'`.
    trailing_backslash: Flag,
}

/// Active state of [`LineScanPhase::ScanTokens`].
#[derive(Clone, Copy)]
struct ScanTokensState {
    /// Current token index being inspected.
    scan: LineTokIdx,
    /// Physical end of the current line segment.
    line_end: BytePos,
    /// Furthest byte offset reached by multiline string/f-string tokens so far.
    extended: BytePos,
    /// Open f-string nesting depth.
    fdepth: InterpDepth,
    /// Open t-string nesting depth.
    tdepth: InterpDepth,
    /// Raised when `pos..line_end` ended with a `\` line continuation.
    trailing_backslash: Flag,
}

/// Single-pass phase for [`logical_line_end`] (zero nested loops).
enum LineScanPhase {
    /// Advance `cursor` byte-by-byte to the physical line end while tracking quotes and `\` escapes.
    FindLineEnd(FindLineState),
    /// Scan tokens across a spanning string, f-string, or t-string starting at `scan`.
    ScanTokens(ScanTokensState),
}

/// Outcome of executing one flat state-machine step inside [`logical_line_end`].
enum LineScanStep {
    /// Continue scanning in the returned phase.
    Continue(LineScanPhase),
    /// Logical line terminates at this final byte offset.
    Done(Offset),
}

/// Execute one step of [`LineScanPhase::FindLineEnd`].
#[inline]
fn step_find_line_end(
    tokens: &[RuffToken],
    source: SourceText<'_>,
    mut state: FindLineState,
) -> LineScanStep {
    let bytes = source.0.as_bytes();
    let len = BytePos(bytes.len());
    if let Some(&byte) = bytes.get(state.cursor.0)
        && byte != b'\n'
        && byte != b'\r'
    {
        if matches!(byte, b'\'' | b'"') && matches!(state.first_quote, OptBytePos::None) {
            state.first_quote = OptBytePos::Some(state.cursor);
        }
        if !matches!(byte, b' ' | b'\t' | b'\x0c') {
            state.trailing_backslash = if byte == b'\\' {
                Flag::Raised
            } else {
                Flag::Lowered
            };
        }
        state.cursor = BytePos(state.cursor.0 + 1_usize);
        return LineScanStep::Continue(LineScanPhase::FindLineEnd(state));
    }
    let line_end = state.cursor;
    let end_idx = LineTokIdx(tokens.partition_point(|tok| tok.end().to_usize() <= line_end.0));
    match classify_line_end_token(tokens, line_end, end_idx, state.first_quote) {
        LineEndProbe::DirectExtend(extended) => {
            LineScanStep::Continue(LineScanPhase::FindLineEnd(FindLineState {
                pos: extended,
                cursor: extended,
                first_quote: OptBytePos::None,
                trailing_backslash: Flag::Lowered,
            }))
        }
        LineEndProbe::ScanFromPos => {
            let prefix = match tokens.get(..end_idx.0) {
                Some(slice) => slice,
                None => tokens,
            };
            let start_idx =
                LineTokIdx(prefix.partition_point(|tok| tok.end().to_usize() <= state.pos.0));
            LineScanStep::Continue(LineScanPhase::ScanTokens(ScanTokensState {
                scan: start_idx,
                line_end,
                extended: line_end,
                fdepth: InterpDepth(0_usize),
                tdepth: InterpDepth(0_usize),
                trailing_backslash: state.trailing_backslash,
            }))
        }
        LineEndProbe::Physical => {
            if state.trailing_backslash == Flag::Raised
                && let OptBytePos::Some(next) = next_continued_line(source, line_end, len)
                && next > state.pos
            {
                LineScanStep::Continue(LineScanPhase::FindLineEnd(FindLineState {
                    pos: next,
                    cursor: next,
                    first_quote: OptBytePos::None,
                    trailing_backslash: Flag::Lowered,
                }))
            } else {
                LineScanStep::Done(byte_pos_to_offset(line_end))
            }
        }
    }
}

/// Execute one step of [`LineScanPhase::ScanTokens`].
#[inline]
fn step_scan_tokens(
    tokens: &[RuffToken],
    source: SourceText<'_>,
    mut state: ScanTokensState,
) -> LineScanStep {
    if let Some(tok) = tokens.get(state.scan.0)
        && !(tok.start().to_usize() > state.extended.0
            && state.fdepth.0 == 0_usize
            && state.tdepth.0 == 0_usize)
    {
        let te = BytePos(tok.end().to_usize());
        let kind = tok.kind();
        if kind == TokenKind::FStringStart {
            state.fdepth.0 += 1_usize;
        } else if kind == TokenKind::FStringEnd {
            state.extended = state.extended.max(te);
            state.fdepth.0 = state.fdepth.0.saturating_sub(1_usize);
        } else if kind == TokenKind::TStringStart {
            state.tdepth.0 += 1_usize;
        } else if kind == TokenKind::TStringEnd {
            state.tdepth.0 = state.tdepth.0.saturating_sub(1_usize);
        } else if kind == TokenKind::String || state.fdepth.0 > 0_usize || state.tdepth.0 > 0_usize
        {
            state.extended = state.extended.max(te);
        } else {
            // Non-string token outside interpolated strings does not extend the logical line.
        }
        state.scan = LineTokIdx(state.scan.0 + 1_usize);
        return LineScanStep::Continue(LineScanPhase::ScanTokens(state));
    }
    if state.extended > state.line_end {
        LineScanStep::Continue(LineScanPhase::FindLineEnd(FindLineState {
            pos: state.extended,
            cursor: state.extended,
            first_quote: OptBytePos::None,
            trailing_backslash: Flag::Lowered,
        }))
    } else if state.trailing_backslash == Flag::Raised
        && let OptBytePos::Some(next) =
            next_continued_line(source, state.line_end, BytePos(source.0.len()))
    {
        LineScanStep::Continue(LineScanPhase::FindLineEnd(FindLineState {
            pos: next,
            cursor: next,
            first_quote: OptBytePos::None,
            trailing_backslash: Flag::Lowered,
        }))
    } else {
        LineScanStep::Done(byte_pos_to_offset(state.line_end))
    }
}

/// Resolve the physical end offset of the Python logical line containing `offset`
/// by following multiline string/f-string/t-string tokens and explicit `\` line continuations.
pub(super) fn logical_line_end(
    tokens: &[RuffToken],
    source: SourceText<'_>,
    offset: Offset,
) -> Offset {
    let len = BytePos(source.0.len());
    let start_pos = match usize::try_from(u32::from(offset)) {
        Ok(raw) => BytePos(raw.min(len.0)),
        Err(_) => len,
    };
    if start_pos >= len {
        return byte_pos_to_offset(len);
    }
    let mut phase = LineScanPhase::FindLineEnd(FindLineState {
        pos: start_pos,
        cursor: start_pos,
        first_quote: OptBytePos::None,
        trailing_backslash: Flag::Lowered,
    });
    loop {
        let step = match phase {
            LineScanPhase::FindLineEnd(state) => step_find_line_end(tokens, source, state),
            LineScanPhase::ScanTokens(state) => step_scan_tokens(tokens, source, state),
        };
        match step {
            LineScanStep::Continue(next_phase) => phase = next_phase,
            LineScanStep::Done(end) => return end,
        }
    }
}
