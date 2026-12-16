//! Verify dispatch selection independently of the pass that consumes these slices.
use super::schema::KindDispatchView;
use crate::compare::types::LiteralWord;
use crate::prefix::types::PrefixKindDispatch;
use crate::prepare::concepts::prefix::types::{
    MatcherPlan, PrefixCondition, PrefixDispatchOffset, PrefixFingerprint, PrefixMatcher,
    PrefixMatcherId, SyntaxPrefixProgram,
};
use ryo_table::table::types::CellWord;
use ryo_tree::tree_read::types::Presence;

#[test]
fn dispatch_borrows_prepared_offsets_and_rebuilds_for_reordered_kinds() {
    let mut program = SyntaxPrefixProgram {
        fingerprint: PrefixFingerprint(10),
        kind_words_snapshot: Box::from([LiteralWord(3), LiteralWord(7)]),
        kind_offsets: Box::from([
            PrefixDispatchOffset(0),
            PrefixDispatchOffset(1),
            PrefixDispatchOffset(1),
        ]),
        kind_entries: Box::from([PrefixMatcherId(0)]),
        matchers: Box::from([PrefixMatcher {
            relation: 0.into(),
            edges_relation: None,
            plan: MatcherPlan::SingleNode {
                required_kinds: Box::from([LiteralWord(3)]),
                condition: PrefixCondition::All(Box::new([])),
                reads_base_text: Presence::Absent,
                needs_text: Presence::Absent,
                needs_span: Presence::Absent,
            },
        }]),
        ..SyntaxPrefixProgram::default()
    };
    let mut cache = PrefixKindDispatch::default();
    let original = [CellWord::from(3_u64), CellWord::from(7_u64)];
    let view = KindDispatchView::from((&program, original.as_slice(), &mut cache));
    assert!(std::ptr::eq(view.offsets, program.kind_offsets.as_ref()));
    let no_words: [LiteralWord; 0] = [];
    assert_eq!(cache.kind_words, no_words);
    let reversed = [original[1], original[0]];
    let remapped = KindDispatchView::from((&program, reversed.as_slice(), &mut cache));
    assert_eq!(
        remapped.offsets,
        [
            PrefixDispatchOffset(0),
            PrefixDispatchOffset(0),
            PrefixDispatchOffset(1)
        ]
    );
    assert_eq!(remapped.entries, [PrefixMatcherId(0)]);
    let repeated = KindDispatchView::from((&program, reversed.as_slice(), &mut cache));
    assert_eq!(repeated.entries, [PrefixMatcherId(0)]);
    let extended = [original[0], original[1], CellWord::from(5_u64)];
    let expanded = KindDispatchView::from((&program, extended.as_slice(), &mut cache));
    assert_eq!(
        expanded.offsets,
        [
            PrefixDispatchOffset(0),
            PrefixDispatchOffset(1),
            PrefixDispatchOffset(1),
            PrefixDispatchOffset(1)
        ]
    );
    let offsets = expanded.offsets.as_ptr();
    let entries = expanded.entries.as_ptr();
    let reused = KindDispatchView::from((&program, extended.as_slice(), &mut cache));
    assert_eq!(reused.offsets.as_ptr(), offsets);
    assert_eq!(reused.entries.as_ptr(), entries);
    program.fingerprint = PrefixFingerprint(11);
    program.matchers = Box::new([]);
    let replaced = KindDispatchView::from((&program, extended.as_slice(), &mut cache));
    assert_eq!(replaced.entries, []);
    assert_eq!(cache.fingerprint, PrefixFingerprint(11));
}
