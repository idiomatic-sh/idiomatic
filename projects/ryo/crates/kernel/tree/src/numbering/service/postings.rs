//! Kind CSR posting list construction, decoded-token flushing, and column reset helpers.

use crate::tree_read::schema::{ImpliedPositions, KindPostings, LatestImplied, PostingState};
use crate::tree_read::types::{
    CachedSpanBits, FileColumns, Implied, KindBits, MaskWord, SyntaxAcceptance, TokenDemand,
    TokenState,
};
use ryo_table::table::types::{Count, Position};

/// Native address of an item within a contiguous storage column.
pub(super) type StorageIndex = usize;

/// Offset in a posting list.
pub(super) type Bucket = usize;

/// Bit within grammar summaries.
pub(super) type GrammarBit = u16;

/// Convert a stored element position to its column index.
pub(super) fn slot(id: Position) -> StorageIndex {
    usize::try_from(u32::from(id)).unwrap_or(usize::MAX)
}

/// Saturating grammar position assigned to an element slot.
pub(super) fn position(index: StorageIndex) -> Position {
    Position::from(u32::try_from(index).unwrap_or(u32::MAX))
}

/// The parser records inferred positions in ascending order.
pub(super) fn implied(positions: &ImpliedPositions, at: Position) -> Implied {
    if let LatestImplied::At(latest) = positions.latest
        && (at == latest || (at < latest && positions.previous.binary_search(&at).is_ok()))
    {
        return Implied::Yes;
    }
    Implied::No
}

/// Append an element to a grammar posting list, extending the vocabulary if necessary.
pub(super) fn list(buckets: &mut Vec<Vec<Position>>, code: Bucket, id: Position) {
    if buckets.len() <= code {
        buckets.resize_with(code + 1, Vec::new);
    }
    if let Some(bucket) = buckets.get_mut(code) {
        bucket.push(id);
    }
}

/// Mark a grammar code in the bounded structural summary.
pub(super) fn mark(words: &mut [MaskWord], code: GrammarBit) {
    if let Some(word) = words.get_mut(usize::from(code / 64)) {
        *word = MaskWord::from(u64::from(*word) | (1 << (code % 64)));
    }
}

/// Clear the flat kind CSR while preserving its reusable heap buffers.
pub(super) fn invalidate_kind_postings(by_kind: &mut KindPostings) {
    by_kind.offsets.clear();
    by_kind.positions.clear();
    by_kind.state = PostingState::Stale;
}

/// Shift pending decoded token keys past the segment's node prefix and merge them into ready records.
pub(super) fn flush_decoded_tokens(columns: &mut FileColumns, first: StorageIndex) {
    let decoded = &mut columns.decoded;
    for record in &mut decoded.pending {
        record.key = position(first.saturating_add(slot(record.key)));
    }
    if decoded.ready.is_empty() {
        std::mem::swap(&mut decoded.ready, &mut decoded.pending);
    } else {
        decoded.ready.append(&mut decoded.pending);
    }
}

/// Build the flat per-kind CSR posting lists in two linear passes over `columns.kind`.
pub(super) fn build_kind_postings(columns: &mut FileColumns) {
    let by_kind = &mut columns.topology.by_kind;
    by_kind.offsets.clear();
    by_kind.positions.clear();
    let count = columns.kind.len();
    if count == 0_usize {
        by_kind.state = PostingState::Ready;
        return;
    }
    assert!(
        u32::try_from(count).is_ok(),
        "element count exceeds the kind posting offset range"
    );
    let max_kind = columns.kind.iter().max().copied().unwrap_or(KindBits::ZERO);
    let offset_len = usize::from(u16::from(max_kind)) + 2;
    by_kind.offsets.resize(offset_len, 0_u32);
    let offsets = by_kind.offsets.as_mut_slice();
    for &kind in &columns.kind {
        let slot_index = usize::from(u16::from(kind)) + 1_usize;
        if let Some(bucket) = offsets.get_mut(slot_index) {
            *bucket += 1_u32;
        }
    }
    let mut running = 0_u32;
    for offset in offsets.iter_mut() {
        running += *offset;
        *offset = running;
    }
    by_kind.positions.resize(count, Position::from(0_u32));
    let positions = by_kind.positions.as_mut_slice();
    for (raw_position, &kind) in (0_u32..).zip(&columns.kind) {
        let bucket_index = usize::from(u16::from(kind));
        if let Some(cursor) = offsets.get_mut(bucket_index) {
            let write_at = usize::try_from(*cursor).unwrap_or(usize::MAX);
            if let Some(dest) = positions.get_mut(write_at) {
                *dest = Position::from(raw_position);
            }
            *cursor += 1_u32;
        }
    }
    offsets.rotate_right(1_usize);
    if let Some(first) = offsets.first_mut() {
        *first = 0_u32;
    }
    by_kind.state = PostingState::Ready;
}

/// Clear all per-file columns and lazy indexes while preserving existing buffer capacities.
pub(super) fn reset_columns(columns: &mut FileColumns) {
    columns.demand = TokenDemand::WithTokens;
    columns.tokens = TokenState::Materialized;
    columns.source_length = Count::ZERO;
    columns.invalid = CachedSpanBits::Uncomputed;
    columns.bounds.clear();
    columns.kind.clear();
    columns.topology.parent.clear();
    columns.field.clear();
    columns.topology.span.clear();
    columns.topology.subtree_end.clear();
    columns.ordinal.clear();
    columns.topology.child_range.clear();
    columns.topology.children.clear();
    columns.topology.nodes = Count::from(0);
    invalidate_kind_postings(&mut columns.topology.by_kind);
    columns.topology.by_field.iter_mut().for_each(Vec::clear);
    columns.present.0.clear();
    let decoded = &mut columns.decoded;
    decoded.ready.clear();
    decoded.pending.clear();
    columns.properties.clear();
    columns.texts.clear();
    columns.diagnostics.clear();
    columns.acceptance = SyntaxAcceptance::Undetermined;
    columns.segments.clear();
    columns.topology.implied.latest = LatestImplied::None;
    columns.topology.implied.previous.clear();
    columns.sets.clear();
    columns.enclosing_sets.clear();
    columns.topology.enclosing.iter_mut().for_each(Vec::clear);
}
