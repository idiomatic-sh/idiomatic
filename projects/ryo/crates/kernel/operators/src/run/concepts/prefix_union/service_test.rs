//! Unit tests for `run::concepts::prefix_union::service` prescreening and short-circuiting.
use super::interface::{
    PrefixExtentServicePort as _, PrefixUnionServicePort, PrefixUnionWriterServicePort as _,
};
use super::types::{UnionMaterialize, UnionState};
use crate::compare::types::LiteralWord;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_resources::types::OpenFileBytes;
use crate::frame_owner::types::FrameLoan;
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::plan_inputs::interface::PlanInputsServicePort as _;
use crate::prefix::types::PrefixResolution;
use crate::prefix::types::{
    MatcherEvalStatus, MatcherFileState, PrefixEpoch, PrefixHitOffset, PrefixScratch,
};
use crate::prepare::concepts::prefix::types::{
    MatcherPlan, PatternKindDispatch, PrefixCondition, PrefixDedup, PrefixFingerprint,
    PrefixMatcher, PrefixMatcherId, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
    SyntaxPrefixProgram, UnionBranch,
};
use crate::prepare::types::PlanInput;
use crate::prepare::types_test as prepared;
use crate::run::concepts::prefix_materialize::types::HitColumns;
use crate::run::concepts::prefix_pattern_eval::types::PatternState;
use crate::run::interface::RunServicePort as _;
use crate::run::service_test::Recording;
use crate::run::types::FileBuffers;
use crate::run::types::NativeExtent;
use crate::run::types::NodeTable;
use crate::run::types::PrefixPassInput;
use crate::run::types::TextCarriage;
use crate::run::types::TraversalFieldWords;
use crate::test_tables::Store;
use crate::test_worker::Context;
use instrumentation::Off;
use instrumentation::recording::{Recorder, Snapshot};
use ryo_symbols::lookup::types::TextLookup;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::Presence;

fn writer<'a, W, R>(
    owner: &'a W,
    frame: &'a mut FileBuffers<Store>,
    resources: &'a mut R,
) -> W::Writer<'a, Store, R>
where
    W: PrefixUnionServicePort,
    R: FileResourcesServicePort,
{
    W::Writer::from((owner, FrameLoan(&mut *frame), resources))
}

#[test]
fn prescreen_union_settles_empty_and_propagates_fallback() {
    let tree = crate::builder::empty_tree();
    let pass = crate::run::concepts::prefix_match::factory::new(Off, tree.lookup().clone());
    let walk = crate::run::concepts::prefix_pattern_walk::factory::new(Off, pass.clone());
    let patterns = crate::run::concepts::prefix_pattern_eval::factory::new(Off, pass.clone(), walk);
    let tables = crate::run::concepts::prefix_materialize::factory::new(
        Off,
        pass,
        patterns.clone(),
        crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
        crate::run::concepts::writers::factory::new(Off),
    );
    check(&super::factory::new(
        Recorder::default(),
        patterns,
        tables,
        crate::run::concepts::writers::factory::new(Off),
    ));
}

fn check<U>(service: &U)
where
    U: PrefixUnionServicePort<Kit = Recorder>,
{
    assert_eq!(service.observer(), &Recording(Snapshot::default()));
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
        U::Extents::from(|_| NativeExtent::Whole).resolve_matcher_extent(&program, union),
        PrefixResolution::Ready(NativeExtent::Whole)
    ));
    assert!(matches!(
        U::Extents::from(|_| NativeExtent::Filled).resolve_matcher_extent(&program, union),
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
    service.prescreen_union_matchers(&program, UnionState::from(&mut scratch));
    assert_eq!(scratch.states[2].status, MatcherEvalStatus::EmptyOwn);

    scratch.states[2].status = MatcherEvalStatus::PendingOwn;
    assert_eq!(
        service.eval_pending_union(
            &program,
            PrefixMatcherId(2),
            &input,
            1.into(),
            &mut PatternState::from(&mut scratch)
        ),
        Ok(())
    );
    assert_eq!(scratch.states[2].status, MatcherEvalStatus::EmptyOwn);
    // A malformed pending branch cannot settle the union or discard the other branch.
    let mut malformed = alternatives();
    malformed.fingerprint = PrefixFingerprint(2);
    // Probe the malformed branch first so a pending sibling cannot short-circuit it.
    malformed.matchers[0].plan =
        crate::run::concepts::prefix_pattern_eval::service_test::invalid_anchor_plan();
    scratch.hit_positions.push(5_u32.into());
    scratch.states[0].status = MatcherEvalStatus::PendingOwn;
    scratch.states[1].status = MatcherEvalStatus::PendingOwn;
    scratch.states[2].status = MatcherEvalStatus::PendingOwn;
    assert_eq!(
        service.eval_pending_union(
            &malformed,
            PrefixMatcherId(2),
            &input,
            1.into(),
            &mut PatternState::from(&mut scratch)
        ),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(scratch.hit_positions, [5_u32.into()]);
    assert_eq!(scratch.states[0].status, MatcherEvalStatus::PendingOwn);
    assert_eq!(scratch.states[1].status, MatcherEvalStatus::PendingOwn);
    assert_eq!(scratch.states[2].status, MatcherEvalStatus::PendingOwn);
    scratch.states[1].status = MatcherEvalStatus::Fallback;
    scratch.states[2].status = MatcherEvalStatus::PendingOwn;
    scratch.union_active.push(PrefixMatcherId(2));
    service.prescreen_union_matchers(&program, UnionState::from(&mut scratch));
    assert_eq!(scratch.states[2].status, MatcherEvalStatus::Fallback);
    check_materialization(service, union, &input);
}

fn check_materialization(
    service: &impl PrefixUnionServicePort,
    union: &PrefixMatcher,
    input: &PrefixPassInput<'_>,
) {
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
    let columns = HitColumns {
        tree: input.tree,
        kind_words: &[],
        field_words: &[],
        text_kinds: &[],
    };
    assert!(matches!(
        writer(service, worker, &mut work.context).materialize_union(&ctx, &columns),
        Ok(PrefixResolution::Fallback)
    ));
    let scratch = worker.scratch.prefix.get_or_insert_default().as_mut();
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
        writer(service, worker, &mut work.context).materialize_union(&ctx, &columns),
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
    prepared::edit_graph(&mut work.plan).prefix.matchers = Box::from([PrefixMatcher {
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
    let frame = work.worker.frame_mut();
    let scratch = frame.scratch.prefix.get_or_insert_default();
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
    let tables = crate::run::concepts::prefix_materialize::factory::new(
        kit.clone(),
        pass,
        patterns.clone(),
        crate::run::concepts::row_groups::factory::new(kit.clone(), ProjectWriter::default()),
        crate::run::concepts::writers::factory::new(kit.clone()),
    );
    let owner = super::factory::new(
        kit.clone(),
        patterns,
        tables,
        crate::run::concepts::writers::factory::new(kit.clone()),
    );
    let columns = HitColumns {
        tree: work.input.tree(),
        kind_words: work.input.kind_words(),
        text_kinds: work.input.text_kinds(),
        field_words: match work.input.field_words() {
            TraversalFieldWords::Fixed(words) | TraversalFieldWords::File(words) => words,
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
        writer(&owner, worker, context).materialize_union(
            &UnionMaterialize {
                program: &work.plan,
                node: work.node,
                branches: &branches,
                extent: NativeExtent::Own,
                file: 0.into(),
            },
            &columns,
        )
    };
    assert!(matches!(
        run(frame, &mut work.context, 0),
        Ok(PrefixResolution::Ready(NodeTable::Empty))
    ));
    frame.scratch.prefix.as_mut().unwrap().states[0].status = MatcherEvalStatus::HitsOwn;
    assert!(matches!(
        run(frame, &mut work.context, 1),
        Err(OperatorFault::ShapeMismatch)
    ));
    assert_eq!(
        frame.scratch.prefix.as_ref().unwrap().hit_positions,
        [1.into()]
    );
    let Ok(PrefixResolution::Ready(NodeTable::Materialized(table))) =
        run(frame, &mut work.context, 0)
    else {
        panic!("expected original hit after retry")
    };
    assert_eq!(table.rows_as_words(), [vec![1]]);
    check_union_spans(&kit, owner.observer());
}

fn check_union_spans(kit: &Recorder, observer: &Recorder) {
    let snapshot = observer.snapshot().expect("both union writes completed");
    assert_eq!(kit.snapshot().expect("injected recorder"), snapshot);
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::prefix_union::service::materialize_union"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.outcomes["Failed"], 1);
    assert_eq!(point.outcomes["Succeeded"], 1);
}

#[test]
fn hits_own_text_uses_the_active_file_dictionary_for_the_union_cell() {
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("text").into(),
        kind: CellKind::Symbol,
    }]);
    let mut work = crate::test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(
            &OperatorCall::Base(0.into()),
            &[PlanInput::Relation(0.into())],
        )],
        &[shape],
        Vec::new(),
        Off,
    )
    .unwrap();
    let tree = work.input.tree.writer(2.into());
    tree.enter_node(0.into(), 0.into(), 0.into());
    tree.token(1.into(), 0.into(), 1.into(), 5.into());
    tree.leave_node(6.into());
    let _done = tree.finished();
    work.context.bytes = b"[name]".to_vec();
    for prior in ["prior", "padding"] {
        let _word = work.context.intern_word(prior.as_bytes().into());
    }
    assert_eq!(
        work.context.find_word(b"name".as_slice().into()),
        TextLookup::Missing
    );
    prepared::edit_graph(&mut work.plan).prefix = alternatives();
    let branches = [UnionBranch {
        matcher: PrefixMatcherId(0),
        output: Box::from([PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Text)]),
        dedup: PrefixDedup::None,
    }];
    let ctx = UnionMaterialize {
        program: &work.plan,
        node: work.node,
        branches: &branches,
        extent: NativeExtent::Own,
        file: 0.into(),
    };
    let columns = HitColumns {
        tree: work.input.tree(),
        kind_words: &[0.into(), 10.into()],
        text_kinds: &[TextCarriage::Omitted, TextCarriage::Carries],
        field_words: &[],
    };
    let worker = work.worker.frame_mut();
    let scratch = worker.scratch.prefix.get_or_insert_default().as_mut();
    scratch.evaluated_fingerprint = work.plan.as_ref().prefix.fingerprint;
    scratch.hit_positions.push(1.into());
    scratch.states.push(MatcherFileState {
        epoch: scratch.file_epoch,
        status: MatcherEvalStatus::HitsOwn,
        hit_end: PrefixHitOffset(1),
        ..Default::default()
    });
    let pass =
        crate::run::concepts::prefix_match::factory::new(Off, work.input.tree_reader().clone());
    let walk = crate::run::concepts::prefix_pattern_walk::factory::new(Off, pass.clone());
    let patterns = crate::run::concepts::prefix_pattern_eval::factory::new(Off, pass.clone(), walk);
    let tables = crate::run::concepts::prefix_materialize::factory::new(
        Off,
        pass,
        patterns.clone(),
        crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
        crate::run::concepts::writers::factory::new(Off),
    );
    let owner = super::factory::new(
        Off,
        patterns,
        tables,
        crate::run::concepts::writers::factory::new(Off),
    );
    let result = writer(&owner, worker, &mut work.context)
        .materialize_union(&ctx, &columns)
        .unwrap();
    let PrefixResolution::Ready(NodeTable::Materialized(table)) = result else {
        panic!("expected the matched token's spelling")
    };
    let TextLookup::Found(id) = work.context.find_word(b"name".as_slice().into()) else {
        panic!("the union writer did not intern the matched spelling in the active dictionary")
    };
    assert_eq!(table.rows_as_words(), [vec![u64::from(u32::from(id))]]);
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

#[test]
fn overlapping_all_kind_branches_emit_one_row_per_distinct_position() {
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
    let tree = work.input.tree.writer(4.into());
    tree.enter_node(0.into(), 0.into(), 0.into());
    tree.token(1.into(), 0.into(), 0.into(), 1.into());
    tree.token(2.into(), 0.into(), 1.into(), 2.into());
    tree.token(1.into(), 0.into(), 2.into(), 3.into());
    tree.leave_node(3.into());
    let _done = tree.finished();
    prepared::edit_graph(&mut work.plan).prefix = alternatives();
    let MatcherPlan::SingleNode { required_kinds, .. } =
        &mut prepared::edit_graph(&mut work.plan).prefix.matchers[1].plan
    else {
        panic!("expected a single-node branch");
    };
    *required_kinds = Box::from([LiteralWord(10), LiteralWord(20)]);
    let branches = [0, 1].map(|id| UnionBranch {
        matcher: PrefixMatcherId(id),
        output: Box::from([PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)]),
        dedup: PrefixDedup::None,
    });
    let ctx = UnionMaterialize {
        program: &work.plan,
        node: work.node,
        branches: &branches,
        extent: NativeExtent::Own,
        file: 0.into(),
    };
    let columns = HitColumns {
        tree: work.input.tree(),
        kind_words: &[0.into(), 10.into(), 20.into()],
        text_kinds: &[],
        field_words: &[],
    };
    let worker = work.worker.frame_mut();
    let scratch = worker.scratch.prefix.get_or_insert_default();
    scratch.evaluated_fingerprint = work.plan.as_ref().prefix.fingerprint;
    scratch.states = vec![
        MatcherFileState {
            epoch: scratch.file_epoch,
            status: MatcherEvalStatus::AllKindsOwn,
            ..MatcherFileState::default()
        };
        2
    ];
    let pass =
        crate::run::concepts::prefix_match::factory::new(Off, work.input.tree_reader().clone());
    let walk = crate::run::concepts::prefix_pattern_walk::factory::new(Off, pass.clone());
    let patterns = crate::run::concepts::prefix_pattern_eval::factory::new(Off, pass.clone(), walk);
    let tables = crate::run::concepts::prefix_materialize::factory::new(
        Off,
        pass,
        patterns.clone(),
        crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
        crate::run::concepts::writers::factory::new(Off),
    );
    let owner = super::factory::new(
        Off,
        patterns,
        tables,
        crate::run::concepts::writers::factory::new(Off),
    );
    let result = writer(&owner, worker, &mut work.context)
        .materialize_union(&ctx, &columns)
        .expect("valid union");
    let PrefixResolution::Ready(NodeTable::Materialized(table)) = result else {
        panic!("the overlapping branches have three distinct hits");
    };
    assert_eq!(table.rows_as_words(), [vec![1], vec![3], vec![2]]);
}
