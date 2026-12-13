//! Tests for `NodeSet`, `ScreenScratch`, `Screens`, and auto-trait guarantees.

use super::types::{
    Availability, NodeSet, Numbering, Occupancy, ScreenRequirements, ScreenScratch, Screens,
    Verdict,
};
use crate::screen::concepts::evaluate::types::{BitWord, WitnessBitMask};
use crate::screen::concepts::position_set::interface::PositionSet as _;
use ryo_plan::BindingNumber;
use ryo_table::{Count, Position};

fn assert_send_sync<T>()
where
    T: Send + Sync,
{
}

fn assert_send<T>()
where
    T: Send,
{
}

#[test]
fn screens_is_send_sync_and_scratch_is_send() {
    assert_send_sync::<Screens>();
    assert_send_sync::<ScreenRequirements>();
    assert_send::<ScreenScratch>();
    assert_ne!(
        Verdict::Skip,
        Verdict::Run,
        "verdict variants must be distinct"
    );
    assert_ne!(
        Numbering::Numbered,
        Numbering::Unnumbered,
        "numbering variants must be distinct"
    );
    assert_ne!(
        Availability::Available,
        Availability::Unavailable,
        "availability variants must be distinct"
    );
}

#[test]
fn node_set_iterates_each_position_once_and_reports_occupancy() {
    let empty_words: [BitWord; 0] = [];
    let empty = NodeSet::from_words(&empty_words);
    assert_eq!(
        empty.occupancy(),
        Occupancy::Empty,
        "empty NodeSet must report Occupancy::Empty"
    );
    assert_eq!(
        empty.iter().count(),
        0_usize,
        "empty NodeSet must yield zero positions"
    );

    let mut mask = WitnessBitMask::default();
    mask.insert_position(Position::from(67_u32));
    mask.insert_position(Position::from(2_u32));
    mask.insert_position(Position::from(67_u32));
    let set = NodeSet::from_words(&mask.words);
    assert_eq!(
        set.occupancy(),
        Occupancy::Occupied,
        "non-empty NodeSet must report Occupancy::Occupied"
    );
    let positions: Vec<Position> = set.iter().collect();
    assert_eq!(
        positions,
        vec![Position::from(2_u32), Position::from(67_u32)],
        "NodeSet::iter must yield each position once in ascending order"
    );
}

#[test]
fn screen_scratch_default_reports_empty_absent_and_zero_deltas() {
    let scratch = ScreenScratch::default();
    assert!(
        scratch
            .absent(BindingNumber(Count::from(0_usize)))
            .is_empty(),
        "default scratch must have no absent inputs"
    );
    assert_eq!(
        scratch.literal_positions(),
        Count::from(0_usize),
        "default scratch must have zero literal positions"
    );
    assert_eq!(
        scratch.distinct_pairs(),
        Count::from(0_usize),
        "default scratch must have zero distinct pairs"
    );
}
