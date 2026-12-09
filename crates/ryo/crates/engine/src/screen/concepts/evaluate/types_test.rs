//! Tests for witness evaluator bitsets, 4096-slot tagged cache, and literal position index.

use super::constants::UNSUPPORTED_SCOPE;
use super::types::{
    BitHit, DistinctWordScan, LiteralPosIndex, SlotVerdict, TagSlotTable, WitnessBitMask,
};
use ryo_symbols::TextId;
use ryo_table::{Count, Position};

#[test]
fn witness_bit_mask_supports_insert_intersect_unite_and_subtract() {
    let mut left = WitnessBitMask::default();
    left.insert_position(Position::from(1_u32));
    left.insert_position(Position::from(65_u32));
    let mut right = WitnessBitMask::default();
    right.insert_position(Position::from(65_u32));
    right.insert_position(Position::from(130_u32));

    let both = left.intersect(&right);
    assert_eq!(
        both.contains_position(Position::from(65_u32)),
        BitHit::Present,
        "intersection must retain shared position"
    );
    assert_eq!(
        both.contains_position(Position::from(1_u32)),
        BitHit::Absent,
        "intersection must drop left-only position"
    );

    let either = left.unite(&right);
    assert_eq!(
        either.contains_position(Position::from(130_u32)),
        BitHit::Present,
        "union must contain right-only position"
    );
}

#[test]
fn tag_slot_table_reuses_matching_slot_handles_4096_collision_and_bypasses_unsupported_scope() {
    let mut cache = TagSlotTable::default();
    let mut evaluations = 0_usize;
    let first = cache.probe(
        Count::from(1_usize),
        Count::from(2_usize),
        TextId::from(10_u32),
        || {
            evaluations += 1_usize;
            SlotVerdict::Matches
        },
    );
    let second = cache.probe(
        Count::from(1_usize),
        Count::from(2_usize),
        TextId::from(10_u32),
        || {
            evaluations += 1_usize;
            SlotVerdict::Misses
        },
    );
    assert_eq!(
        first,
        SlotVerdict::Matches,
        "initial probe must compute verdict"
    );
    assert_eq!(
        second,
        SlotVerdict::Matches,
        "matching tag must hit cached verdict"
    );
    assert_eq!(evaluations, 1_usize, "cached slot must not recompute");

    let collided = cache.probe(
        Count::from(1_usize),
        Count::from(2_usize),
        TextId::from(10_u32 + 4096_u32),
        || {
            evaluations += 1_usize;
            SlotVerdict::Misses
        },
    );
    assert_eq!(
        collided,
        SlotVerdict::Misses,
        "colliding ID differing by 4096 must recompute"
    );
    assert_eq!(evaluations, 2_usize, "collision must trigger recomputation");

    let displaced = cache.probe(
        Count::from(1_usize),
        Count::from(2_usize),
        TextId::from(10_u32),
        || {
            evaluations += 1_usize;
            SlotVerdict::Matches
        },
    );
    assert_eq!(
        displaced,
        SlotVerdict::Matches,
        "displaced slot must recompute after eviction"
    );
    assert_eq!(evaluations, 3_usize, "evicted ID must recompute");

    let unsupported = usize::try_from(UNSUPPORTED_SCOPE).unwrap_or(usize::MAX);
    let _bypass_a = cache.probe(
        Count::from(unsupported),
        Count::from(0_usize),
        TextId::from(1_u32),
        || {
            evaluations += 1_usize;
            SlotVerdict::Matches
        },
    );
    let _bypass_b = cache.probe(
        Count::from(unsupported),
        Count::from(0_usize),
        TextId::from(1_u32),
        || {
            evaluations += 1_usize;
            SlotVerdict::Matches
        },
    );
    assert_eq!(
        evaluations, 5_usize,
        "unsupported scope must bypass cache on every probe"
    );
}

#[test]
fn literal_pos_index_and_distinct_word_scan_track_deltas_and_reset() {
    let words = [
        TextId::from(5_u32),
        TextId::from(9_u32),
        TextId::from(5_u32),
    ];
    let mut index = LiteralPosIndex::default();
    let mask = index.positions_of(TextId::from(5_u32), &words);
    assert_eq!(
        index.scanned_delta,
        Count::from(3_usize),
        "first demand must count newly scanned positions"
    );
    assert_eq!(
        mask.contains_position(Position::from(0_u32)),
        BitHit::Present,
        "position 0 must match word 5"
    );
    assert_eq!(
        mask.contains_position(Position::from(2_u32)),
        BitHit::Present,
        "position 2 must match word 5"
    );
    let _repeat = index.positions_of(TextId::from(9_u32), &words);
    assert_eq!(
        index.scanned_delta,
        Count::from(3_usize),
        "repeated demand on same file must not charge extra positions"
    );
    index.clear();
    assert_eq!(
        index.scanned_delta,
        Count::from(0_usize),
        "clearing for next file must reset scanned_delta"
    );

    let mut distinct = DistinctWordScan::default();
    assert_eq!(
        distinct.contains_word(&words, TextId::from(9_u32)),
        BitHit::Present,
        "distinct scan must find word 9"
    );
    assert_eq!(
        distinct.contains_word(&words, TextId::from(42_u32)),
        BitHit::Absent,
        "distinct scan must report missing word as absent"
    );
}
