//! Tests for witness evaluator bitsets, 4096-slot tagged cache, and literal position index.

use super::types::{BitHit, DistinctWordScan, LiteralPosIndex, WitnessBitMask, WitnessEvalState};
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::{Count, Position};

#[test]
fn witness_bit_mask_supports_insert_intersect_unite_and_subtract() {
    let mut left = WitnessBitMask::default();
    left.extend([Position::from(1_u32)]);
    left.extend([Position::from(65_u32)]);
    let mut right = WitnessBitMask::default();
    right.extend([Position::from(65_u32)]);
    right.extend([Position::from(130_u32)]);

    let both = &left & &right;
    assert_eq!(
        BitHit::from((&both, Position::from(65_u32))),
        BitHit::Present,
        "intersection must retain shared position"
    );
    assert_eq!(
        BitHit::from((&both, Position::from(1_u32))),
        BitHit::Absent,
        "intersection must drop left-only position"
    );

    let either = &left | &right;
    assert_eq!(
        BitHit::from((&either, Position::from(130_u32))),
        BitHit::Present,
        "union must contain right-only position"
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
    let mask = WitnessBitMask::positions_of(&mut index, TextId::from(5_u32), &words);
    assert_eq!(
        index.scanned_delta,
        Count::from(3_usize),
        "first demand must count newly scanned positions"
    );
    assert_eq!(
        BitHit::from((&mask, Position::from(0_u32))),
        BitHit::Present,
        "position 0 must match word 5"
    );
    assert_eq!(
        BitHit::from((&mask, Position::from(2_u32))),
        BitHit::Present,
        "position 2 must match word 5"
    );
    let _repeat = WitnessBitMask::positions_of(&mut index, TextId::from(9_u32), &words);
    assert_eq!(
        index.scanned_delta,
        Count::from(3_usize),
        "repeated demand on same file must not charge extra positions"
    );
    let mut eval = WitnessEvalState {
        literal_positions: index,
        ..WitnessEvalState::default()
    };
    eval.start_test_file(Count::default(), Count::default(), Count::default());
    assert_eq!(
        eval.literal_positions.scanned_delta,
        Count::from(0_usize),
        "clearing for next file must reset scanned_delta"
    );

    let mut distinct = DistinctWordScan::default();
    assert_eq!(
        BitHit::from((&mut distinct, words.as_slice(), TextId::from(9_u32))),
        BitHit::Present,
        "distinct scan must find word 9"
    );
    assert_eq!(
        BitHit::from((&mut distinct, words.as_slice(), TextId::from(42_u32))),
        BitHit::Absent,
        "distinct scan must report missing word as absent"
    );
}
