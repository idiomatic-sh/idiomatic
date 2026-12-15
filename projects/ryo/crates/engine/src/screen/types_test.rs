//! Tests for `NodeSet`, `ScreenScratch`, `Screens`, and auto-trait guarantees.

use super::types::{
    Availability, NodeSet, Numbering, Occupancy, ScreenRequirements, ScreenScratch, Screens,
    Verdict,
};
use crate::screen::concepts::position_set::interface::PositionSet as _;
use crate::screen::concepts::proved_nodes::interface::ProvedNodes as _;
use crate::screen::concepts::screen_results::interface::ScreenResults as _;
use crate::screen::concepts::witness_run::types::{BitWord, WitnessBitMask};
use ryo_plan::lower::types::BindingNumber;
use ryo_table::table::types::{Count, Position};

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

#[test]
fn worker_cleanup_forgets_file_results_and_only_invalidates_ephemeral_words() {
    use super::concepts::screen_cleanup::interface::ScreenCleanup as _;
    use super::concepts::witness_run::types::TaggedSlot;
    use super::concepts::witness_scratch::interface::WitnessScratch as _;
    use ryo_symbols::lookup::types::{TextCount, TextId};
    use ryo_tree::tree_read::types::Presence;

    let binding = BindingNumber(Count::from(0_usize));
    let mut scratch = ScreenScratch::default();
    let _old = scratch.absent.insert(binding, vec![Presence::Present]);
    scratch.eval.tag_cache.slots = vec![
        TaggedSlot {
            subject: TextId::from(1_u32),
            ..TaggedSlot::default()
        },
        TaggedSlot {
            subject: TextId::from(2_u32),
            ..TaggedSlot::default()
        },
    ];
    assert_eq!(scratch.absent(binding), &[Presence::Present]);
    let capacity = scratch.eval.tag_cache.slots.capacity();
    let _old_masks = scratch
        .exact
        .insert(binding, vec![WitnessBitMask::default()]);
    scratch.eval.literal_positions.scanned_delta = Count::from(3_usize);
    scratch.eval.distinct_pairs = Count::from(4_usize);
    scratch.end_file_and_shrink();
    assert!(!scratch.exact.contains_key(&binding));
    assert_eq!(scratch.literal_positions(), Count::from(0_usize));
    // Pair counts are reset at the start of the next evaluation.
    scratch.eval.reset_file(
        Count::from(0_usize),
        Count::from(0_usize),
        Count::from(0_usize),
    );
    assert_eq!(scratch.distinct_pairs(), Count::from(0_usize));
    assert_eq!(scratch.absent(binding), &[]);
    scratch.clear_ephemeral_words(TextCount::from(2_u64));
    assert_eq!(scratch.eval.tag_cache.slots.capacity(), capacity);
    let subjects: Vec<_> = scratch
        .eval
        .tag_cache
        .slots
        .iter()
        .map(|slot| slot.subject)
        .collect();
    assert_eq!(
        subjects,
        [TextId::from(1_u32), TaggedSlot::default().subject]
    );
}

#[test]
fn uncertified_root_keeps_the_next_certificates_mask_aligned() {
    use super::concepts::compile::types::{
        BindingWitnessPlan, DOMAIN_EMPTY, NEED_EMPTY, RootCertificate, RootIndex,
    };
    use super::concepts::exact::types::LocationColumn;
    use ryo_operators::RuleOrdinal;
    use ryo_tree::tree_read::types::Presence;

    let mut screens = Screens::empty();
    let binding = BindingNumber(Count::from(0_usize));
    screens.program.roots = vec![NEED_EMPTY; 2];
    let _old = screens.program.by_binding.insert(
        binding,
        BindingWitnessPlan {
            rule: RuleOrdinal::from(0_u32),
            roots: Box::new([RootIndex(0), RootIndex(1)]),
            crossing_count: Count::from(0_usize),
            domain_roots: Box::new([]),
            filled_reads: Box::new([]),
            has_late_reads: Presence::Absent,
        },
    );
    screens.program.exact.push(RootCertificate {
        root: RootIndex(1),
        nodes: DOMAIN_EMPTY,
        guard: NEED_EMPTY,
        facts: Box::new([]),
        columns: Box::new([LocationColumn::Node]),
    });
    let mut scratch = ScreenScratch::default();
    let masks = [3_u32, 67].map(|position| {
        let mut mask = WitnessBitMask::default();
        mask.insert_position(Position::from(position));
        mask
    });
    let _prior_masks = scratch.exact.insert(binding, Vec::from(masks));
    let mut results = scratch.located(&screens, binding);
    let certified = results.next().expect("second root has a certificate");
    assert_eq!(certified.columns, &[LocationColumn::Node]);
    assert_eq!(
        certified.nodes.iter().collect::<Vec<_>>(),
        [Position::from(67_u32)]
    );
    assert!(results.next().is_none());
}
