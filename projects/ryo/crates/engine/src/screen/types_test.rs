//! Tests for `NodeSet`, `ScreenScratch`, `Screens`, and auto-trait guarantees.
use super::concepts::compile::types::{BindingWitnessPlan, RootCertificate, RootIndex};
use super::concepts::exact::types::{LocationColumn, Proof};
use super::concepts::witness_run::types::TaggedSlot;
use super::interface::ScreenCleanupServicePort as _;
use super::types::{
    Availability, ExactMaskRange, LocatedNodesIter, NodeSet, Numbering, Occupancy, RootColumnsIter,
    ScreenRequirements, ScreenResults, ScreenScratch, Screens, Verdict,
};
use crate::screen::concepts::compile::constants::{DOMAIN_EMPTY, NEED_EMPTY};
use crate::screen::concepts::witness_run::types::{BitWord, WitnessBitMask};
use crate::screen::service_test as screening;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::lower::types::BindingNumber;
use ryo_symbols::lookup::types::{TextCount, TextId};
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_read::types::Presence;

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
        Occupancy::from(&empty),
        Occupancy::Empty,
        "empty NodeSet must report Occupancy::Empty"
    );
    assert_eq!(
        empty.into_iter().count(),
        0_usize,
        "empty NodeSet must yield zero positions"
    );

    let mut mask = WitnessBitMask::default();
    mask.extend([Position::from(67_u32)]);
    mask.extend([Position::from(2_u32)]);
    mask.extend([Position::from(67_u32)]);
    let set = NodeSet::from_words(&mask.words);
    assert_eq!(
        Occupancy::from(&set),
        Occupancy::Occupied,
        "non-empty NodeSet must report Occupancy::Occupied"
    );
    let positions: Vec<Position> = set.into_iter().collect();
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
        &scratch[BindingNumber(Count::from(0_usize))].is_empty(),
        "default scratch must have no absent inputs"
    );
    assert_eq!(
        ScreenResults::from(&scratch).literal_positions,
        Count::from(0_usize),
        "default scratch must have zero literal positions"
    );
    assert_eq!(
        ScreenResults::from(&scratch).distinct_pairs,
        Count::from(0_usize),
        "default scratch must have zero distinct pairs"
    );
}

#[test]
fn worker_cleanup_forgets_file_results_and_only_invalidates_ephemeral_words() {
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
    assert_eq!(&scratch[binding], &[Presence::Present]);
    let capacity = scratch.eval.tag_cache.slots.capacity();
    scratch.exact_masks.push(WitnessBitMask::default());
    scratch.exact_masks_len = Count::from(1_usize);
    let _old_masks = scratch.exact.insert(
        binding,
        ExactMaskRange {
            start: Count::from(0_usize),
            end: Count::from(1_usize),
        },
    );
    scratch.eval.literal_positions.scanned_delta = Count::from(3_usize);
    scratch.eval.distinct_pairs = Count::from(4_usize);
    screening::cleanup(&screening::new_screen_service(), &mut scratch).end_file_and_shrink();
    assert!(!scratch.exact.contains_key(&binding));
    assert_eq!(
        ScreenResults::from(&scratch).literal_positions,
        Count::from(0_usize)
    );
    // Pair counts are reset at the start of the next evaluation.
    scratch.eval.start_test_file(
        Count::from(0_usize),
        Count::from(0_usize),
        Count::from(0_usize),
    );
    assert_eq!(
        ScreenResults::from(&scratch).distinct_pairs,
        Count::from(0_usize)
    );
    assert_eq!(&scratch[binding], &[]);
    screening::cleanup(&screening::new_screen_service(), &mut scratch)
        .clear_ephemeral_words(TextCount::from(2_u64));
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
        columns: Box::new([
            crate::screen::concepts::exact::types::ExactOutputColumn::Location(
                LocationColumn::Node,
            ),
        ]),
        location_columns: Some(Box::new([LocationColumn::Node])),
        distinct: Presence::Absent,
    });
    let mut columns = RootColumnsIter::from((&screens, binding));
    assert!(matches!(columns.next(), Some(Proof::Unproven)));
    assert!(matches!(
        columns.next(),
        Some(Proof::Proven([LocationColumn::Node]))
    ));
    assert!(columns.next().is_none());
    let mut scratch = ScreenScratch::default();
    let masks = [3_u32, 67].map(|position| {
        let mut mask = WitnessBitMask::default();
        mask.extend([Position::from(position)]);
        mask
    });
    scratch.exact_masks.extend(masks);
    scratch.exact_masks_len = Count::from(scratch.exact_masks.len());
    let _prior_masks = scratch.exact.insert(
        binding,
        ExactMaskRange {
            start: Count::from(0_usize),
            end: scratch.exact_masks_len,
        },
    );
    let mut results = LocatedNodesIter::from((&scratch, &screens, binding));
    let certified = results.next().expect("second root has a certificate");
    assert_eq!(certified.columns, &[LocationColumn::Node]);
    assert_eq!(
        certified.nodes.into_iter().collect::<Vec<_>>(),
        [Position::from(67_u32)]
    );
    assert!(results.next().is_none());
}
