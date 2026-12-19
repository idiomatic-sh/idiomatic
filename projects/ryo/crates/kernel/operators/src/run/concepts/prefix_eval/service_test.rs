//! Unit proofs for `run::concepts::prefix_eval::service` direct CSR scanning.
#![cfg(test)]

use super::interface::{ActivePassServicePort as _, PrefixEvalServicePort};
use crate::compare::types::LiteralWord;
use crate::file_resources::types::OpenFileBytes;
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::prefix::types::{MatcherEvalStatus, PrefixEpoch, PrefixScratch};
use crate::prepare::concepts::prefix::types::{
    BytePredicate, MatcherPlan, PatternKindDispatch, PrefixAtom, PrefixCondition,
    PrefixFingerprint, PrefixMatcher, PrefixMatcherId, PrefixPatternBytes, PrefixPredicateId,
    SyntaxPrefixProgram,
};
use crate::run::service_test::Recording;
use crate::run::types::{NativeExtent, PrefixPassInput, TextCarriage};
use instrumentation::recording::{Recorder, Snapshot};

use ryo_table::table::types::{CellWord, Count, Offset, Position};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::Presence;

#[test]
fn active_pass_records_exact_hits_and_rejects_missing_vocabulary() {
    let mut scratch = PrefixScratch::default();
    let source = b"match_me other".to_vec();
    let mut tree = crate::run_factory::empty_tree();
    let sink = tree.writer(Count::from(4_usize));
    sink.enter_node(0_u16.into(), 0_u16.into(), Offset::from(0));
    sink.token(1_u16.into(), 0_u16.into(), Offset::from(0), Offset::from(8));
    sink.token(
        1_u16.into(),
        0_u16.into(),
        Offset::from(9),
        Offset::from(14),
    );
    sink.leave_node(Offset::from(14));
    let _done = sink.finished();

    let program = SyntaxPrefixProgram {
        fingerprint: PrefixFingerprint(42),
        kind_words_snapshot: Box::new([]),
        kind_offsets: Box::new([]),
        kind_entries: Box::new([]),
        pattern_dispatch: PatternKindDispatch::default(),
        predicates: Box::from([BytePredicate::Eq(PrefixPatternBytes(
            b"match_me".to_vec().into(),
        ))]),
        texts: Box::new([]),
        matchers: Box::from([PrefixMatcher {
            relation: 0.into(),
            edges_relation: None,
            plan: MatcherPlan::SingleNode {
                required_kinds: Box::from([LiteralWord(101)]),
                condition: PrefixCondition::All(Box::from([PrefixAtom::Text(PrefixPredicateId(
                    0,
                ))])),
                reads_base_text: Presence::Present,
                needs_text: Presence::Present,
                needs_span: Presence::Absent,
            },
        }]),
        node_to_binding: Box::new([]),
        node_to_matcher: Box::new([]),
    };
    scratch.active_epoch = PrefixEpoch(1);
    scratch.active_marks = vec![PrefixEpoch(1)];
    scratch.active_list = vec![PrefixMatcherId(0)];

    let kind_words = [CellWord::from(100_u64), CellWord::from(101_u64)];
    let text_kinds = [TextCarriage::Omitted, TextCarriage::Carries];
    let input = PrefixPassInput {
        tree: tree.as_ref(),
        source: OpenFileBytes::from(source.as_slice()),
        kind_words: &kind_words,
        field_words: &[],
        text_kinds: &text_kinds,
    };
    let kit = Recorder::default();
    let pass = crate::run::concepts::prefix_match::factory::new(kit.clone(), tree.lookup().clone());
    let walk = crate::run::concepts::prefix_pattern_walk::factory::new(kit.clone(), pass.clone());
    let patterns =
        crate::run::concepts::prefix_pattern_eval::factory::new(kit.clone(), pass.clone(), walk);
    let tables = crate::run::concepts::prefix_materialize::factory::new(
        kit.clone(),
        pass.clone(),
        patterns.clone(),
        crate::run::concepts::row_groups::factory::new(kit.clone(), ProjectWriter::default()),
        crate::run::concepts::writers::factory::new(kit.clone()),
    );
    let unions = crate::run::concepts::prefix_union::factory::new(
        kit.clone(),
        patterns.clone(),
        tables,
        crate::run::concepts::writers::factory::new(kit.clone()),
    );
    check(
        &super::factory::new(kit.clone(), pass, patterns, unions),
        &program,
        &input,
        &mut scratch,
    );
    let recorded = kit.snapshot().unwrap();
    let point = &recorded.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::prefix_eval::service::run_active_pass"];
    assert_eq!(point.calls, 3);
}

fn check<W>(
    service: &W,
    program: &SyntaxPrefixProgram,
    input: &PrefixPassInput<'_>,
    scratch: &mut PrefixScratch,
) where
    W: PrefixEvalServicePort<Kit = Recorder>,
{
    assert_eq!(service.observer(), &Recording(Snapshot::default()));
    W::Active::from((service, &mut *scratch, |_| NativeExtent::Own))
        .run_active_pass(program, input);
    assert_eq!(scratch.states[0].status, MatcherEvalStatus::HitsOwn);
    assert_eq!(scratch.hit_positions, vec![Position::from(1_u32)]);
    for words in [&input.kind_words[..1], &input.kind_words[..0]] {
        W::Active::from((service, &mut *scratch, |_| {
            panic!("missing vocabulary must decline before extent lookup")
        }))
        .run_active_pass(
            program,
            &PrefixPassInput {
                kind_words: words,
                ..*input
            },
        );
        assert_eq!(scratch.hit_positions, Vec::<Position>::new());
    }
}
