//! Unit tests for `run::concepts::prefix_union::service` prescreening and short-circuiting.
use super::interface::{PrefixUnionServicePort, PrefixUnionWriterServicePort};
use super::types::UnionMaterialize;
use crate::compare::types::LiteralWord;
use crate::file_resources::types::OpenFileBytes;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::plan_inputs::interface::PlanInputsServicePort as _;
use crate::prefix::types::{
    MatcherEvalStatus, MatcherFileState, PrefixEpoch, PrefixHitOffset, PrefixScratch,
};
use crate::prepare::concepts::prefix::types::{
    MatcherPlan, PatternKindDispatch, PrefixCondition, PrefixDedup, PrefixFingerprint,
    PrefixMatcher, PrefixMatcherId, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
    SyntaxPrefixProgram, UnionBranch,
};
use crate::prepare::types::PlanInput;
use crate::run::concepts::prefix_materialize::types::{HitColumns, PrefixResolution};
use crate::run::interface::RunServicePort as _;
use crate::run::types::FieldWords;
use crate::run::types::FileBuffers;
use crate::run::types::NativeExtent;
use crate::run::types::NodeTable;
use crate::run::types::PrefixPassInput;
use crate::run::types::WorkerStorage;
use crate::test_tables::{Store, TestTable};
use crate::test_worker::Context;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::Presence;

#[test]
fn prescreen_union_settles_empty_and_propagates_fallback() {
    let tree = crate::builder::empty_tree();
    let pass = crate::run::concepts::prefix_match::factory::new(Off, tree.lookup().clone());
    let walk = crate::run::concepts::prefix_pattern_walk::factory::new(Off, pass.clone());
    let patterns = crate::run::concepts::prefix_pattern_eval::factory::new(Off, pass.clone(), walk);
    let tables =
        crate::run::concepts::prefix_materialize::factory::new(Off, pass, patterns.clone());
    check(&super::factory::new(Off, patterns, tables));
}

fn check(service: &impl PrefixUnionServicePort) {
    let program = alternatives();
    let tree = crate::builder::empty_tree();
    let input = PrefixPassInput {
        tree: tree.as_ref(),
        source: OpenFileBytes::from([].as_slice()),
        kind_words: &[],
        field_words: &[],
        text_kinds: &[],
    };
    let union = &program.matchers[2];
    assert!(matches!(
        service.resolve_matcher_extent(&program, union, |_| NativeExtent::Whole),
        PrefixResolution::Ready(NativeExtent::Whole)
    ));
    assert!(matches!(
        service.resolve_matcher_extent(&program, union, |_| NativeExtent::Filled),
        PrefixResolution::Fallback
    ));
    let mk = |status: MatcherEvalStatus| MatcherFileState {
        epoch: PrefixEpoch(1),
        status,
        hit_start: PrefixHitOffset(0),
        hit_end: PrefixHitOffset(0),
    };
    let mut scratch = PrefixScratch {
        file_epoch: PrefixEpoch(1),
        states: vec![
            mk(MatcherEvalStatus::EmptyOwn),
            mk(MatcherEvalStatus::EmptyOwn),
            mk(MatcherEvalStatus::PendingOwn),
        ],
        union_active: vec![PrefixMatcherId(2)],
        ..PrefixScratch::default()
    };
    service.prescreen_union_matchers(&program, &mut scratch);
    assert_eq!(scratch.states[2].status, MatcherEvalStatus::EmptyOwn);

    scratch.states[2].status = MatcherEvalStatus::PendingOwn;
    service.eval_pending_union(&program, PrefixMatcherId(2), &input, 1.into(), &mut scratch);
    assert_eq!(scratch.states[2].status, MatcherEvalStatus::EmptyOwn);
    scratch.states[1].status = MatcherEvalStatus::Fallback;
    scratch.states[2].status = MatcherEvalStatus::PendingOwn;
    scratch.union_active.push(PrefixMatcherId(2));
    service.prescreen_union_matchers(&program, &mut scratch);
    assert_eq!(scratch.states[2].status, MatcherEvalStatus::Fallback);
    let mut work = crate::test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(
            &OperatorCall::Base(0.into()),
            &[PlanInput::Relation(0.into())],
        )],
        &[crate::test_dispatch::numeric_shape(1)],
        Vec::new(),
        Off,
    )
    .unwrap();
    let MatcherPlan::Union(branches) = &union.plan else {
        panic!("missing union")
    };
    let ctx = UnionMaterialize {
        program: &work.plan,
        node: work.node,
        branches,
        extent: NativeExtent::Own,
        file: 0.into(),
    };
    let worker = work.worker.frame_mut();
    check_writer(
        &mut service.writer(&mut worker.store, &mut work.context),
        &mut worker.scratch,
        &ctx,
        &HitColumns {
            tree: input.tree,
            kind_words: &[],
            field_words: &[],
            text_kinds: &[],
        },
    );
}

fn check_writer(
    service: &mut impl PrefixUnionWriterServicePort<Store>,
    buffers: &mut WorkerStorage<TestTable, Shape>,
    ctx: &UnionMaterialize<'_>,
    columns: &HitColumns<'_>,
) {
    assert!(matches!(
        service.materialize_union(ctx, buffers, columns),
        Ok(PrefixResolution::Fallback)
    ));
    let scratch = buffers.prefix_mut();
    scratch.evaluated_fingerprint = ctx.program.as_ref().prefix.fingerprint;
    scratch.states = vec![
        MatcherFileState {
            epoch: scratch.file_epoch,
            status: MatcherEvalStatus::EmptyOwn,
            ..Default::default()
        };
        2
    ];
    assert!(matches!(
        service.materialize_union(ctx, buffers, columns),
        Ok(PrefixResolution::Ready(NodeTable::Empty))
    ));
}

#[test]
fn materialize_union_restores_hits_after_a_fault_and_ignores_empty_branches() {
    let mut work = crate::test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(
            &OperatorCall::Base(0.into()),
            &[PlanInput::Relation(0.into())],
        )],
        &[crate::test_dispatch::numeric_shape(1)],
        Vec::new(),
        Off,
    )
    .unwrap();
    work.plan.0.prefix.matchers = Box::from([PrefixMatcher {
        relation: 0.into(),
        edges_relation: None,
        plan: MatcherPlan::SingleNode {
            required_kinds: Box::default(),
            condition: PrefixCondition::Always,
            reads_base_text: Presence::Absent,
            needs_text: Presence::Absent,
            needs_span: Presence::Absent,
        },
    }]);
    let scratch = work.worker.frame_mut().scratch.prefix_mut();
    scratch.hit_positions.push(1.into());
    scratch.states.push(MatcherFileState {
        epoch: scratch.file_epoch,
        status: MatcherEvalStatus::EmptyOwn,
        hit_end: PrefixHitOffset(1),
        ..Default::default()
    });
    let kit = Recorder::default();
    let pass = crate::run::concepts::prefix_match::factory::new(
        kit.clone(),
        work.input.tree_reader().clone(),
    );
    let walk = crate::run::concepts::prefix_pattern_walk::factory::new(kit.clone(), pass.clone());
    let patterns =
        crate::run::concepts::prefix_pattern_eval::factory::new(kit.clone(), pass.clone(), walk);
    let tables =
        crate::run::concepts::prefix_materialize::factory::new(kit.clone(), pass, patterns.clone());
    let owner = super::factory::new(kit.clone(), patterns, tables);
    let columns = HitColumns {
        tree: work.input.tree(),
        kind_words: work.input.kind_words(),
        text_kinds: work.input.text_kinds(),
        field_words: match work.input.field_words() {
            FieldWords::Fixed(words) | FieldWords::File(words) => words,
        },
    };

    let run = |worker: &mut FileBuffers<Store>, context: &mut Context<_>, register| {
        let branches = [UnionBranch {
            matcher: PrefixMatcherId(0),
            output: Box::from([PrefixOutCol::Tree(
                PrefixReg(register),
                PrefixPhysicalCol::Id,
            )]),
            dedup: PrefixDedup::None,
        }];
        owner.writer(&mut worker.store, context).materialize_union(
            &UnionMaterialize {
                program: &work.plan,
                node: work.node,
                branches: &branches,
                extent: NativeExtent::Own,
                file: 0.into(),
            },
            &mut worker.scratch,
            &columns,
        )
    };
    assert!(matches!(
        run(work.worker.frame_mut(), &mut work.context, 0),
        Ok(PrefixResolution::Ready(NodeTable::Empty))
    ));
    work.worker.frame_mut().scratch.prefix_mut().states[0].status = MatcherEvalStatus::HitsOwn;
    assert!(matches!(
        run(work.worker.frame_mut(), &mut work.context, 1),
        Err(OperatorFault::ShapeMismatch)
    ));
    assert_eq!(
        work.worker.frame_mut().scratch.prefix_mut().hit_positions,
        [1.into()]
    );
    let Ok(PrefixResolution::Ready(NodeTable::Materialized(table))) =
        run(work.worker.frame_mut(), &mut work.context, 0)
    else {
        panic!("expected original hit after retry")
    };
    assert_eq!(table.rows_as_words(), [vec![1]]);
    let snapshot = kit.snapshot().expect("both union writes completed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::prefix_union::service::materialize_union"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.outcomes["Failed"], 1);
    assert_eq!(point.outcomes["Succeeded"], 1);
}

fn alternatives() -> SyntaxPrefixProgram {
    let single = |kind: u64| PrefixMatcher {
        relation: 0.into(),
        edges_relation: None,
        plan: MatcherPlan::SingleNode {
            required_kinds: Box::from([LiteralWord(kind)]),
            condition: PrefixCondition::Always,
            reads_base_text: Presence::Absent,
            needs_text: Presence::Absent,
            needs_span: Presence::Absent,
        },
    };
    SyntaxPrefixProgram {
        fingerprint: PrefixFingerprint(1),
        kind_words_snapshot: Box::new([]),
        kind_offsets: Box::new([]),
        kind_entries: Box::new([]),
        pattern_dispatch: PatternKindDispatch::default(),
        predicates: Box::new([]),
        texts: Box::new([]),
        matchers: Box::from([
            single(10),
            single(20),
            PrefixMatcher {
                relation: 0.into(),
                edges_relation: None,
                plan: MatcherPlan::Union(Box::from([
                    UnionBranch {
                        matcher: PrefixMatcherId(0),
                        output: Box::new([]),
                        dedup: PrefixDedup::None,
                    },
                    UnionBranch {
                        matcher: PrefixMatcherId(1),
                        output: Box::new([]),
                        dedup: PrefixDedup::None,
                    },
                ])),
            },
        ]),
        node_to_binding: Box::new([]),
        node_to_matcher: Box::new([]),
    }
}
