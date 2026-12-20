//! Unit proofs for `run::concepts::prefix::service` lifecycle and shrinking.
#![cfg(test)]
use super::constants::{SOFT_CAP_PREFIX_ACTIVE, SOFT_CAP_PREFIX_HITS};
use super::interface::{
    PrefixScratchServicePort as _, PrefixSelectionServicePort as _, PrefixServicePort,
};
use super::types::{
    MatcherEvalStatus, MatcherFileState, PrefixEpoch, PrefixHitOffset, PrefixScratch,
    PrefixSuspendDepth, SpanEpochs,
};
use crate::file_resources::types::OpenFileBytes;
use crate::file_run::interface::FileSessionServicePort as _;
use crate::frame_owner::interface::FrameOwnerServicePort as _;
use crate::frame_owner::types::FrameLoan;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::prefix::types::PrefixResolution;
use crate::prefix_file::interface::PrefixFileServicePort as _;
use crate::prefix_pass::interface::PrefixPassServicePort as _;
use crate::prepare::concepts::prefix::types::{
    MatcherPlan, PrefixCondition, PrefixDedup, PrefixFingerprint, PrefixMatcher, PrefixMatcherId,
    PrefixMaterializeMode, PrefixNodeBinding, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use crate::prepare::types::PreparedProgram;
use crate::prepare::types_test as prepared;
use crate::run::concepts::{
    prefix_eval, prefix_match, prefix_materialize, prefix_pattern_eval, prefix_pattern_walk,
    prefix_union, row_groups,
};
use crate::run::interface::RunServicePort;
use crate::run::service_test::Calls;
use crate::run::types::PrefixPassInput;
use crate::steps::types::RelationInput;
use crate::test_tables::{Store, TestTable};
use crate::test_worker::Work;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    prepare::types::PlanInput, run::types::FileBuffers, run::types::NativeExtent,
    run::types::NodeTable, run::types::TextCarriage,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::types::Count;
use ryo_table::table::types::Position;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::Presence;

fn reset<W>(prefix: &W, buffers: &mut FileBuffers<Store>)
where
    W: PrefixServicePort,
{
    let _fresh = W::Selection::from((prefix, &mut buffers.scratch, |_| {
        panic!("activation cannot request an extent")
    }));
}

#[test]
fn a_fresh_selection_forgets_previous_roots_but_preserves_the_file_and_program_cache() {
    let prefix = crate::run_factory::prefix(Off, &crate::run_factory::empty_tree());
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let prior = buffers.scratch.prefix.get_or_insert_default();
    prior.active_epoch = PrefixEpoch(7);
    prior.active_marks.push(PrefixEpoch(7));
    prior.active_list.push(PrefixMatcherId(0));
    prior.file_epoch = PrefixEpoch(3);
    prior.root_cache_fp = PrefixFingerprint(11);
    let _previous = prior
        .root_matchers
        .insert(0.into(), Box::from([PrefixMatcherId(0)]));

    reset(&prefix, &mut buffers);
    let next = buffers.scratch.prefix.as_deref().unwrap();
    assert_eq!(next.active_epoch, PrefixEpoch(8));
    assert_eq!(next.active_list, Vec::<PrefixMatcherId>::new());
    assert_eq!(next.file_epoch, PrefixEpoch(3));
    assert_eq!(next.root_cache_fp, PrefixFingerprint(11));
    assert_eq!(
        next.root_matchers[&0.into()].as_ref(),
        &[PrefixMatcherId(0)]
    );
}

#[test]
fn empty_program_reports_absent_and_end_file_shrinks_oversized_hits() {
    let prefix = crate::run_factory::prefix(Off, &crate::run_factory::empty_tree());
    let program = PreparedProgram::default();
    assert_eq!(prefix.has_matchers(&program), Presence::Absent);
    assert_eq!(
        usize::from(prefix.compiled_matcher_count(&program)),
        0_usize
    );
    assert_eq!(usize::from(prefix.compiled_node_count(&program)), 0_usize);

    let mut owner = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    reset(&prefix, owner.lend().0);
    let scratch = owner
        .lend()
        .0
        .scratch
        .prefix
        .get_or_insert_default()
        .as_mut();
    scratch
        .hit_positions
        .resize(SOFT_CAP_PREFIX_HITS * 2, Position::from(0));
    scratch.root_cache_fp = PrefixFingerprint(7);
    scratch.dispatch_cache.fingerprint = PrefixFingerprint(7);
    scratch.dispatch_cache.kind_entries.push(PrefixMatcherId(3));
    let _old = scratch
        .root_matchers
        .insert(0.into(), Box::from([PrefixMatcherId(3)]));
    owner.ended();
    let after_file = owner
        .view()
        .0
        .scratch
        .prefix
        .as_deref()
        .expect("initialized matcher");
    assert_eq!(after_file.hit_positions.len(), 0_usize);
    assert_eq!(after_file.root_cache_fp, PrefixFingerprint(7));
    assert_eq!(after_file.dispatch_cache.fingerprint, PrefixFingerprint(7));
    assert_eq!(after_file.root_matchers.len(), 1);
    assert!(after_file.hit_positions.capacity() <= SOFT_CAP_PREFIX_HITS);
    owner.request_ended();
    let after_request = owner
        .view()
        .0
        .scratch
        .prefix
        .as_deref()
        .expect("initialized matcher");
    assert!(after_request.root_matchers.is_empty());
    assert_eq!(after_request.root_cache_fp, PrefixFingerprint(0));
    assert_eq!(
        after_request.dispatch_cache.fingerprint,
        PrefixFingerprint(0)
    );
    assert_eq!(after_request.dispatch_cache.kind_entries.len(), 0_usize);
}

fn attempt<Tree, Words, D>(
    state: &mut Work<Tree, Words, D>,
) -> Result<Option<NodeTable<TestTable>>, OperatorFault>
where
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    D: RunServicePort<Store>,
{
    state.worker.file()(&mut state.input, &mut state.context)
        .try_materialize(&state.plan, state.node)
        .map(Option::from)
}

#[test]
fn try_materialize_ignores_unbound_nodes_and_reports_fallback_empty_and_faults() {
    let kit = Recorder::default();

    let mut work = crate::test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(
            &OperatorCall::Base(0.into()),
            &[PlanInput::Relation(0.into())],
        )],
        &[crate::test_dispatch::numeric_shape(1)],
        Vec::new(),
        kit.clone(),
    )
    .unwrap();
    work.input.extent = NativeExtent::Own;
    work.input.text_policy = vec![TextCarriage::Omitted, TextCarriage::Carries];
    work.context.bytes.clear();
    {
        let writer = work.input.tree.writer(2.into());
        writer.enter_node(0.into(), 0.into(), 0.into());
        writer.token(1.into(), 0.into(), 0.into(), 1.into());
        writer.leave_node(1.into());
        let _root = writer.finished();
    }
    let scratch = work
        .worker
        .frame_mut()
        .scratch
        .prefix
        .get_or_insert_default()
        .as_mut();
    scratch.hit_positions.push(1.into());
    scratch.states.push(MatcherFileState {
        epoch: scratch.file_epoch,
        status: MatcherEvalStatus::EmptyOwn,
        hit_end: PrefixHitOffset(1),
        ..Default::default()
    });
    assert!(matches!(attempt(&mut work), Ok(None)));
    let prefix = &mut prepared::edit_graph(&mut work.plan).prefix;
    prefix.node_to_binding = Box::from([Some(PrefixNodeBinding {
        matcher: PrefixMatcherId(0),
        output: Box::from([PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)]),
        dedup: PrefixDedup::None,
        mode: PrefixMaterializeMode::Direct,
    })]);
    assert!(matches!(attempt(&mut work), Ok(None)));
    prepared::edit_graph(&mut work.plan).prefix.matchers = Box::from([PrefixMatcher {
        relation: 0.into(),
        edges_relation: None,
        plan: MatcherPlan::SingleNode {
            required_kinds: Box::default(),
            condition: PrefixCondition::Always,
            reads_base_text: Presence::Present,
            needs_text: Presence::Present,
            needs_span: Presence::Absent,
        },
    }]);
    // This binding and epoch are live. Suspension alone must prevent dispatch
    // and leave the same matcher usable once the enclosing scan resumes.
    work.worker
        .frame_mut()
        .scratch
        .prefix
        .get_or_insert_default()
        .as_mut()
        .suspended_depth = PrefixSuspendDepth(1);
    assert!(matches!(attempt(&mut work), Ok(None)));
    work.worker
        .frame_mut()
        .scratch
        .prefix
        .get_or_insert_default()
        .as_mut()
        .suspended_depth = PrefixSuspendDepth(0);
    assert!(matches!(attempt(&mut work), Ok(Some(NodeTable::Empty))));
    work.worker
        .frame_mut()
        .scratch
        .prefix
        .get_or_insert_default()
        .as_mut()
        .states[0]
        .status = MatcherEvalStatus::HitsOwn;
    assert!(matches!(
        attempt(&mut work),
        Err(OperatorFault::InvalidSpan)
    ));
    let snapshot = kit
        .snapshot()
        .expect("prefix attempts close on every outcome");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::prefix::service::try_materialize"];
    assert_eq!(point.calls, 3);
    for name in ["Empty", "Fallback", "Failed"] {
        assert_eq!(point.outcomes[name], 1);
    }
}

#[test]
fn unused_workers_do_not_allocate_prefix_storage_at_file_or_request_boundaries() {
    let mut owner = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    owner.clear_file_memo();
    owner.ended();
    owner.request_ended();
    assert!(owner.view().0.scratch.prefix.is_none());
}

fn check(service: &(impl PrefixServicePort + ObservationServicePort<Kit = Recorder>)) {
    let activate = "ryo_operators::prefix::service::activate_nodes";
    assert_eq!(service.operation_observer(), &Calls(activate, 0));
    let empty = PreparedProgram::default();
    let mut active = PreparedProgram::default();
    prepared::edit_graph(&mut active).prefix.matchers = Box::from([PrefixMatcher {
        relation: 0.into(),
        edges_relation: None,
        plan: MatcherPlan::SingleNode {
            required_kinds: Box::default(),
            condition: PrefixCondition::Always,
            reads_base_text: Presence::Present,
            needs_text: Presence::Present,
            needs_span: Presence::Absent,
        },
    }]);
    prepared::edit_graph(&mut active).prefix.node_to_matcher =
        Box::from([Some(PrefixMatcherId(0)), None, Some(PrefixMatcherId(0))]);
    let binding = PrefixNodeBinding {
        matcher: PrefixMatcherId(0),
        output: Box::from([PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)]),
        dedup: PrefixDedup::None,
        mode: PrefixMaterializeMode::Direct,
    };
    prepared::edit_graph(&mut active).prefix.node_to_binding =
        Box::from([Some(binding.clone()), None, Some(binding)]);
    assert_eq!(service.has_matchers(&empty), Presence::Absent);
    assert_eq!(service.has_matchers(&active), Presence::Present);
    assert_eq!(service.compiled_matcher_count(&empty), Count::from(0_usize));
    assert_eq!(
        service.compiled_matcher_count(&active),
        Count::from(1_usize)
    );
    assert_eq!(service.compiled_node_count(&empty), Count::from(0_usize));
    assert_eq!(service.compiled_node_count(&active), Count::from(2_usize));
    let tree = crate::run_factory::empty_tree();
    let input = PrefixPassInput {
        tree: tree.as_ref(),
        source: OpenFileBytes::from([].as_slice()),
        kind_words: &[100_u64.into()],
        field_words: &[],
        text_kinds: &[TextCarriage::Omitted],
    };
    check_active_selection(service, &active, &empty, &input);
    assert_eq!(service.operation_observer(), &Calls(activate, 6));
}

fn check_active_selection<W>(
    service: &W,
    active: &PreparedProgram,
    empty: &PreparedProgram,
    input: &PrefixPassInput<'_>,
) where
    W: PrefixServicePort,
{
    check_selection_epochs(service, active, input);
    check_pass_resolvers(service, active, input);
    let mut work = crate::test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(
            &OperatorCall::Base(0.into()),
            &[PlanInput::Relation(0.into())],
        )],
        &[crate::test_dispatch::numeric_shape(1)],
        Vec::new(),
        Off,
    )
    .unwrap();
    work.input.extent = NativeExtent::Own;
    let mut buffers = FileBuffers::from(Store::<false>::default());
    W::Selection::from((service, &mut buffers.scratch, |_| {
        panic!("activation cannot request an extent")
    }))
    .activate_root(empty, 0.into());
    assert!(buffers.scratch.prefix.is_none());
    let mut fresh = W::Selection::from((service, &mut buffers.scratch, |_| {
        panic!("unexpected relation")
    }));
    fresh.activate_nodes(empty, &[]);
    fresh.execute_active_pass(empty, input);
    assert!(buffers.scratch.prefix.is_none());
    W::Selection::from((service, &mut buffers.scratch, |_| {
        panic!("activation cannot request an extent")
    }))
    .activate_nodes(active, &[0.into(), 1.into(), 2.into()]);

    let selected = buffers.scratch.prefix.as_deref().unwrap();
    assert_eq!(selected.active_list, [PrefixMatcherId(0)]);
    let mut selection = W::Selection::from((service, &mut buffers.scratch, |_| NativeExtent::Own));
    selection.begin_active_selection();
    selection.activate_root(active, 0.into());
    selection.activate_root(active, 0.into());
    selection.execute_active_pass(active, input);
    let scanned = buffers.scratch.prefix.as_deref().unwrap();
    assert_eq!(scanned.active_list, [PrefixMatcherId(0)]);
    assert_eq!(scanned.states[0].status, MatcherEvalStatus::EmptyOwn);
    assert_eq!(scanned.states[0].epoch, PrefixEpoch(1));
    {
        let frame = FrameLoan(&mut buffers);
        let mut file = W::File::from((service, frame, &work.input, &mut work.context));
        assert_eq!(
            file.probe_active_matcher(active, 0.into()),
            Presence::Present
        );
        assert_eq!(
            file.probe_active_matcher(active, 1.into()),
            Presence::Absent
        );
        assert_eq!(
            file.probe_active_matcher(active, 2.into()),
            Presence::Present
        );
        assert!(matches!(
            file.materialize_active_matcher(active, 0.into()),
            Ok(PrefixResolution::Ready(NodeTable::Empty))
        ));
        assert!(matches!(
            file.materialize_active_matcher(active, 1.into()),
            Ok(PrefixResolution::Fallback)
        ));
    }
    // A warm worker can switch to a matcher-free program even when
    // execution is driven by roots rather than an explicit node list.
    let mut none = W::Selection::from((service, &mut buffers.scratch, |_| {
        panic!("unexpected relation")
    }));
    none.activate_root(empty, 0.into());
    none.execute_active_pass(empty, input);
    let retired = buffers.scratch.prefix.as_deref().unwrap();
    assert_eq!(retired.active_list, Vec::<PrefixMatcherId>::new());
    assert_eq!(retired.file_epoch, PrefixEpoch(2));
    assert_eq!(retired.states[0].epoch, PrefixEpoch(1));
    {
        let frame = FrameLoan(&mut buffers);
        let mut file = W::File::from((service, frame, &work.input, &mut work.context));
        assert_eq!(
            file.probe_active_matcher(active, 0.into()),
            Presence::Absent
        );
        assert!(matches!(
            file.materialize_active_matcher(active, 0.into()),
            Ok(PrefixResolution::Fallback)
        ));
    }
    let mut next_selection = W::Selection::from((service, &mut buffers.scratch, |_| {
        panic!("empty selection resolved a relation")
    }));
    next_selection.activate_root(active, 0.into());
    next_selection.activate_nodes(active, &[]);
    next_selection.execute_active_pass(active, input);
    let scratch = buffers.scratch.prefix.as_deref().unwrap();
    assert_eq!(scratch.active_list, Vec::<PrefixMatcherId>::new());
    assert_eq!(scratch.file_epoch, PrefixEpoch(3));
    assert_eq!(scratch.states[0].epoch, PrefixEpoch(1));
}

fn check_pass_resolvers<W>(service: &W, program: &PreparedProgram, input: &PrefixPassInput<'_>)
where
    W: PrefixServicePort,
{
    let mut buffers = FileBuffers::from(Store::<false>::default());
    // A resolver belongs to one pass. Reusing matcher storage must not reuse the old extent.
    for (epoch, extent, expected) in [
        (1, NativeExtent::Whole, MatcherEvalStatus::EmptyWhole),
        (2, NativeExtent::Own, MatcherEvalStatus::EmptyOwn),
        (3, NativeExtent::Whole, MatcherEvalStatus::EmptyWhole),
    ] {
        let mut relations = Vec::new();
        let mut selection = W::Selection::from((service, &mut buffers.scratch, |relation| {
            relations.push(relation);
            extent
        }));
        selection.activate_nodes(program, &[0.into(), 2.into()]);
        selection.execute_active_pass(program, input);
        assert_eq!(relations, [RelationInput::from(0)]);
        let scratch = buffers.scratch.prefix.as_deref().unwrap();
        assert_eq!(scratch.active_list, [PrefixMatcherId(0)]);
        assert_eq!(scratch.states[0].epoch, PrefixEpoch(epoch));
        assert_eq!(scratch.states[0].status, expected);
    }
    // A fresh selection is empty even when the last pass populated the worker.
    let mut inherited = Vec::new();
    let empty = W::Selection::from((service, &mut buffers.scratch, |relation| {
        inherited.push(relation);
        NativeExtent::Own
    }));
    empty.execute_active_pass(program, input);
    assert_eq!(inherited, Vec::<RelationInput>::new());
    let scratch = buffers.scratch.prefix.as_deref().unwrap();
    assert_eq!(scratch.active_list, Vec::<PrefixMatcherId>::new());
    assert_eq!(scratch.file_epoch, PrefixEpoch(4));
    assert_eq!(scratch.states[0].epoch, PrefixEpoch(3));
}

fn check_selection_epochs<W>(service: &W, program: &PreparedProgram, input: &PrefixPassInput<'_>)
where
    W: PrefixServicePort,
{
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let cold = W::Selection::from((service, &mut buffers.scratch, |_| {
        panic!("cold pass resolved an inactive matcher")
    }));
    cold.execute_active_pass(program, input);
    let scratch = buffers.scratch.prefix.as_deref_mut().unwrap();
    assert_eq!(scratch.active_epoch, PrefixEpoch(1));
    assert_eq!(scratch.active_list, Vec::<PrefixMatcherId>::new());
    assert_eq!(scratch.states.len(), 0);
    scratch.active_epoch = PrefixEpoch(u32::MAX);
    scratch.active_marks = vec![PrefixEpoch(1), PrefixEpoch(u32::MAX)];
    scratch.active_list.push(PrefixMatcherId(1));
    {
        let _wrapped = W::Selection::from((service, &mut buffers.scratch, |_| {
            panic!("activation cannot request an extent")
        }));
    }
    let wrapped = buffers.scratch.prefix.as_deref().unwrap();
    assert_eq!(wrapped.active_epoch, PrefixEpoch(1));
    assert_eq!(wrapped.active_marks, [PrefixEpoch(0), PrefixEpoch(0)]);
    assert_eq!(wrapped.active_list, Vec::<PrefixMatcherId>::new());
}

#[test]
fn shared_prefix_contract_distinguishes_matchers_from_bound_nodes() {
    let tree = crate::run_factory::empty_tree();
    let pass = prefix_match::factory::new(Off, tree.lookup().clone());
    let walk = prefix_pattern_walk::factory::new(Off, pass.clone());
    let patterns = prefix_pattern_eval::factory::new(Off, pass.clone(), walk);
    let tables = prefix_materialize::factory::new(
        Off,
        pass.clone(),
        patterns.clone(),
        row_groups::factory::new(Off, ProjectWriter::default()),
        crate::run::concepts::writers::factory::new(Off),
    );
    let unions = prefix_union::factory::new(
        Off,
        patterns.clone(),
        tables.clone(),
        crate::run::concepts::writers::factory::new(Off),
    );
    let scan_kit = Recorder::default();
    let scan = prefix_eval::factory::new(scan_kit.clone(), pass, patterns.clone(), unions.clone());
    let kit = Recorder::default();
    check(&super::factory::new(
        kit.clone(),
        scan,
        patterns,
        tables,
        unions,
    ));
    // Each pass must reach the selected scanner, with its own observer.
    let scan_point = "ryo_operators::run::concepts::prefix_eval::service::run_active_pass";
    assert_eq!(scan_kit, Calls(scan_point, 8));
    assert_eq!(kit, Calls(scan_point, 0));
    let recorded = kit.snapshot().unwrap();
    let points = &recorded.threads[&std::thread::current().id()].points;
    // Repeating the same root uses the cached discovery on the second visit.
    assert_eq!(
        points["ryo_operators::prefix::service::discover_root_matchers"].calls,
        1
    );
    assert_eq!(
        points["ryo_operators::prefix::service::activate_nodes"].calls,
        6
    );
    assert_eq!(
        points["ryo_operators::prefix::service::execute_active_pass"].calls,
        8
    );
}

#[test]
fn wrapping_invalidates_matcher_and_span_epochs() {
    let mut scratch = PrefixScratch {
        file_epoch: PrefixEpoch(u32::MAX),
        states: vec![MatcherFileState {
            epoch: PrefixEpoch(1),
            ..MatcherFileState::default()
        }],
        span_epochs: SpanEpochs {
            spans_valid_own: vec![PrefixEpoch(1); 2],
            spans_invalid_own: vec![PrefixEpoch(1); 2],
            spans_valid_whole: vec![PrefixEpoch(1); 2],
            spans_invalid_whole: vec![PrefixEpoch(1); 2],
            all_spans_valid_own: PrefixEpoch(1),
            all_spans_invalid_own: PrefixEpoch(1),
            all_spans_valid_whole: PrefixEpoch(1),
            all_spans_invalid_whole: PrefixEpoch(1),
        },
        ..PrefixScratch::default()
    };
    assert_eq!(scratch.bump_file_epoch(), PrefixEpoch(1));
    let spans = &scratch.span_epochs;
    assert_eq!(spans.spans_valid_own, [PrefixEpoch(0); 2]);
    assert_eq!(spans.spans_invalid_own, [PrefixEpoch(0); 2]);
    assert_eq!(spans.spans_valid_whole, [PrefixEpoch(0); 2]);
    assert_eq!(spans.spans_invalid_whole, [PrefixEpoch(0); 2]);
    assert_eq!(spans.all_spans_valid_own, PrefixEpoch(0));
    assert_eq!(spans.all_spans_invalid_own, PrefixEpoch(0));
    assert_eq!(spans.all_spans_valid_whole, PrefixEpoch(0));
    assert_eq!(spans.all_spans_invalid_whole, PrefixEpoch(0));
    assert_eq!(scratch.states[0].epoch, PrefixEpoch(0));
    scratch.span_epochs.spans_valid_whole[1] = PrefixEpoch(1);
    assert_eq!(scratch.bump_file_epoch(), PrefixEpoch(2));
    assert_eq!(
        scratch.span_epochs.spans_valid_whole,
        [PrefixEpoch(0), PrefixEpoch(1)]
    );
}

#[test]
fn file_cleanup_reuses_dispatch_until_the_request_ends() {
    fn check(scratch: &mut PrefixScratch) {
        scratch.file_epoch = PrefixEpoch(6);
        assert_eq!(scratch.bump_file_epoch(), PrefixEpoch(7));
        scratch.root_cache_fp = PrefixFingerprint(31);
        let _previous = scratch
            .root_matchers
            .insert(2.into(), Box::new([PrefixMatcherId(3)]));
        scratch.dispatch_cache.fingerprint = PrefixFingerprint(47);
        let pending = &mut scratch.desc_stack.0;
        pending.resize(2 * SOFT_CAP_PREFIX_ACTIVE, Position::from(2_u32));
        let large = pending.capacity();
        scratch.clear_file();
        assert_eq!(scratch.file_epoch, PrefixEpoch(8));
        assert_eq!(scratch.desc_stack.0, []);
        assert_eq!(scratch.desc_stack.0.capacity(), large);
        scratch.hit_positions.push(Position::from(3_u32));
        scratch.end_file_and_shrink();
        assert_eq!(scratch.file_epoch, PrefixEpoch(9));
        assert_eq!(scratch.hit_positions, []);
        assert!(scratch.desc_stack.0.capacity() < large);
        assert_eq!(scratch.root_cache_fp, PrefixFingerprint(31));
        assert_eq!(
            scratch.root_matchers[&2.into()].as_ref(),
            [PrefixMatcherId(3)]
        );
        assert_eq!(scratch.dispatch_cache.fingerprint, PrefixFingerprint(47));
        scratch.active_list.push(PrefixMatcherId(3));
        scratch.clear_request();
        assert_eq!(scratch.file_epoch, PrefixEpoch(10));
        assert_eq!(scratch.active_list, []);
        assert_eq!(scratch.root_cache_fp, PrefixFingerprint(0));
        assert_eq!(scratch.root_matchers.len(), 0);
        assert_eq!(scratch.dispatch_cache.fingerprint, PrefixFingerprint(0));
    }

    let mut scratch = PrefixScratch::default();
    check(&mut scratch);
    let mut boxed = Box::new(PrefixScratch::default());
    check(&mut boxed);
}
