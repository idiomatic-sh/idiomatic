//! Unit proofs for `run::concepts::prefix_materialize::service` suspension and empty guards.
#![cfg(test)]
use super::types::{KindPositions, MatchSource, PendingMatcher, WriteSpec};
use crate::compare::types::LiteralWord;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::prefix::types::PrefixResolution;
use crate::prefix::types::PrefixSuspendDepth;
use crate::prefix::types::{MatcherEvalStatus, MatcherFileState};
use crate::prefix_file::interface::PrefixFileServicePort as _;
use crate::prepare::concepts::prefix::types::PrefixMatcherId;
use crate::prepare::concepts::prefix::types::{
    PrefixDedup, PrefixOutCol, PrefixPhysicalCol, PrefixReg, SyntaxPrefixProgram,
};
use crate::prepare::types::PlanInput;
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use crate::run::concepts::prefix_materialize::interface::{
    PrefixMaterializeServicePort, PrefixWriterServicePort,
};
use crate::run::concepts::prefix_materialize::types::HitColumns;
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::run::concepts::row_groups::service_test::{self as grouping, Projection};
use crate::run::interface::RunServicePort as _;
use crate::run::service_test::Calls;
use crate::run::service_test::Recording;
use crate::run::types::FileBuffers;
use crate::run::types::NodeTable;
use crate::run::types::TextCarriage;
use crate::run::types::WorkerStorage;
use crate::run::types::{NativeExtent, TraversalFieldWords};
use crate::steps::types::PlanNodeId;
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use crate::test_worker as builder;
use crate::test_worker::{Context, Inputs};
use instrumentation::Off;
use instrumentation::recording::{Recorder, Snapshot};
use std::borrow::Cow;

use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextLookup;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, Position};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::{EmbeddedMapping, EmbeddedText, FileColumns, Presence};
use std::collections::BTreeMap;
use std::ptr;
use std::sync::atomic::Ordering;

fn writer<'a, W, R>(
    owner: &'a W,
    store: &'a mut Store,
    resources: &'a mut R,
) -> W::Writer<'a, Store, R>
where
    W: PrefixMaterializeServicePort,
    R: FileResourcesServicePort,
{
    W::Writer::from((owner, store, resources))
}

#[test]
fn try_materialize_declines_suspended_and_unbound_nodes() {
    let inputs = Inputs {
        tables: Vec::new(),
        hosted: Vec::new(),
        closed: false,
        file: 0.into(),
        fail_next_fill: false,
        tree: builder::empty_tree(),
        grammar_kinds: TestTable::vocabulary([]),
        grammar_fields: TestTable::vocabulary([]),
        text_policy: Vec::new(),
        extent: NativeExtent::Own,
    };
    let resources = Context {
        dictionaries: ryo_symbols::factory::new(Off),
        rendered: BTreeMap::new(),
        dictionary: ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default()),
        bytes: Vec::new(),
    };
    let owner = builder::prefix(Off, &inputs.tree);
    check_declined(&owner, &inputs, resources);
}

fn check_declined<W, D, R>(owner: &W, inputs: &D, mut resources: R)
where
    W: PrefixServicePort,
    D: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let program = PreparedProgram::default();
    for depth in [PrefixSuspendDepth(1), PrefixSuspendDepth(0)] {
        buffers
            .scratch
            .prefix
            .get_or_insert_default()
            .as_mut()
            .suspended_depth = depth;
        let answer = W::File::from((owner, &mut buffers, inputs, &mut resources))
            .materialize_active_matcher(&program, PlanNodeId::from(0_u32))
            .expect("no fault");
        assert!(matches!(answer, PrefixResolution::Fallback));
    }
}

#[test]
fn write_hit_tuples_releases_partial_output_and_reports_the_original_fault() {
    let kit = Recorder::default();
    let mut work = builder::restore_graph(
        builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(
            &OperatorCall::Base(0.into()),
            &[PlanInput::Relation(0.into())],
        )],
        &[test_dispatch::numeric_shape(1)],
        Vec::new(),
        Off,
    )
    .unwrap();
    {
        let tree = work.input.tree.writer(3.into());
        tree.enter_node(0.into(), 0.into(), 0.into());
        tree.token(1.into(), 0.into(), 0.into(), 1.into());
        tree.token(1.into(), 0.into(), 1.into(), 2.into());
        tree.leave_node(2.into());
        let _root = tree.finished();
    }
    work.input.text_policy = vec![TextCarriage::Omitted, TextCarriage::Carries];
    work.context.bytes = b"a".to_vec();
    let spec = WriteSpec {
        program: &SyntaxPrefixProgram::default(),
        node: work.node,
        shape: &test_dispatch::numeric_shape(1),
        output: &[PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)],
        child_counts: &[],
        stride: 1.into(),
        dedup: PrefixDedup::None,
        validate_base_text: Presence::Present,
        extent: NativeExtent::Own,
        file: 0.into(),
    };
    let pass = crate::run::concepts::prefix_match::factory::new(
        kit.clone(),
        work.input.tree_reader().clone(),
    );
    let walk = crate::run::concepts::prefix_pattern_walk::factory::new(kit.clone(), pass.clone());
    let patterns =
        crate::run::concepts::prefix_pattern_eval::factory::new(kit.clone(), pass.clone(), walk);
    let owner = super::factory::new(
        kit.clone(),
        pass,
        patterns.clone(),
        crate::run::concepts::row_groups::factory::new(kit.clone()),
    );
    let columns = HitColumns {
        tree: work.input.tree(),
        kind_words: work.input.kind_words(),
        text_kinds: work.input.text_kinds(),
        field_words: match work.input.field_words() {
            TraversalFieldWords::Fixed(words) | TraversalFieldWords::File(words) => words,
        },
    };

    let positions = [1.into(), 2.into()];
    let mut write = |context: &mut Context<_>| {
        let buffers = work.worker.frame_mut();
        writer(&owner, &mut buffers.store, context).write_hit_tuples(
            &mut buffers.scratch,
            &columns,
            &spec,
            &positions,
        )
    };
    assert!(matches!(
        write(&mut work.context),
        Err(OperatorFault::InvalidSpan)
    ));
    work.context.bytes.push(b'b');
    let Ok(NodeTable::Materialized(table)) = write(&mut work.context) else {
        panic!("valid source must produce two rows")
    };
    assert_eq!(table.rows_as_words(), [vec![1], vec![2]]);
    let snapshot = kit
        .snapshot()
        .expect("writer spans close after both attempts");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::prefix_materialize::service::write_hit_tuples"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.outcomes["Failed"], 1);
    assert_eq!(point.outcomes["Succeeded"], 1);
}

#[test]
fn scoped_projection_uses_the_active_dictionary_and_releases_duplicate_rows() {
    let tree = builder::empty_tree();
    let pass = crate::run::concepts::prefix_match::factory::new(Off, tree.lookup().clone());
    let walk = crate::run::concepts::prefix_pattern_walk::factory::new(Off, pass.clone());
    let patterns = crate::run::concepts::prefix_pattern_eval::factory::new(Off, pass.clone(), walk);
    let (groups, calls) = grouping::traced(Projection::All);
    let kit = Recorder::default();
    check(&super::factory::new(kit.clone(), pass, patterns, groups));
    let snapshot = kit.snapshot().expect("prefix projection closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::collections::operators::project::item::project"];
    assert_eq!(point.calls, 2);
    assert_eq!(calls.first_rows.load(Ordering::Relaxed), 2);
}

fn check(service: &impl PrefixMaterializeServicePort<Kit = Recorder>) {
    assert_eq!(service.observer(), &Recording(Snapshot::default()));
    let mut work = builder::restore_graph(
        builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(
            &OperatorCall::Base(0.into()),
            &[PlanInput::Relation(0.into())],
        )],
        &[test_dispatch::numeric_shape(1)],
        Vec::new(),
        Off,
    )
    .unwrap();
    let tree = work.input.tree.writer(2.into());
    tree.enter_node(0.into(), 0.into(), 0.into());
    tree.token(1.into(), 0.into(), 0.into(), 1.into());
    tree.leave_node(1.into());
    let _done = tree.finished();
    work.context.bytes = b"z".to_vec();
    let _prior = work.context.intern_word(b"prior".as_slice().into());
    assert_eq!(
        work.context.find_word(b"z".as_slice().into()),
        TextLookup::Missing
    );
    let buffers = work.worker.frame_mut();
    assert_eq!(buffers.store.pooled_tables(), 0);
    let projection =
        "ryo_operators::operator_catalog::collections::operators::project::item::project";
    assert_eq!(
        writer(service, &mut buffers.store, &mut work.context).operation_observer(),
        &Calls(projection, 0)
    );
    let projected = check_writer(
        &mut writer(service, &mut buffers.store, &mut work.context),
        &mut buffers.scratch,
        work.input.tree(),
        work.node,
    );
    // The intermediate source must return to the store before another writer opens.
    assert_eq!(buffers.store.pooled_tables(), 1);
    let TextLookup::Found(id) = work.context.find_word(b"z".as_slice().into()) else {
        panic!("the selected file dictionary did not receive the spelling")
    };
    assert_eq!(u64::from(projected), u64::from(u32::from(id)));
    check_deduplication(
        &mut writer(service, &mut buffers.store, &mut work.context),
        &mut buffers.scratch,
        work.node,
    );
    assert_eq!(
        writer(service, &mut buffers.store, &mut work.context).operation_observer(),
        &Calls(projection, 2)
    );
}

fn check_writer(
    service: &mut impl PrefixWriterServicePort<Store>,
    scratch: &mut WorkerStorage<TestTable, Shape>,
    tree: &FileColumns,
    node: PlanNodeId,
) -> CellWord {
    let columns = HitColumns {
        tree,
        kind_words: &[10.into(), 11.into()],
        field_words: &[],
        text_kinds: &[TextCarriage::Omitted, TextCarriage::Carries],
    };
    let spec = WriteSpec {
        program: &SyntaxPrefixProgram::default(),
        node,
        shape: &test_dispatch::numeric_shape(1),
        output: &[PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)],
        child_counts: &[],
        stride: 1.into(),
        dedup: PrefixDedup::Distinct,
        validate_base_text: Presence::Present,
        extent: NativeExtent::Own,
        file: 0.into(),
    };
    let initial = MatcherFileState {
        status: MatcherEvalStatus::PendingOwn,
        ..Default::default()
    };
    assert!(matches!(
        service.resolve_pending_state(
            PendingMatcher {
                program: spec.program,
                matcher_id: PrefixMatcherId(0)
            },
            spec.extent,
            initial,
            scratch,
            &columns
        ),
        Ok(PrefixResolution::Fallback)
    ));
    assert_eq!(service.validate_hit(&spec, &[1.into()], &columns), Ok(()));
    let projected = service
        .project_hit(
            &spec,
            PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Text),
            &[1.into()],
            &columns,
            &mut scratch.spelling,
        )
        .unwrap();
    let Ok(NodeTable::Materialized(distinct)) =
        service.write_hit_tuples(scratch, &columns, &spec, &[1.into(), 1.into()])
    else {
        panic!("expected the distinct projection of two identical hits")
    };
    assert_eq!(distinct.rows_as_words(), [vec![1]]);
    assert!(matches!(
        service.materialize_prefix(
            &PreparedProgram::default(),
            node,
            scratch,
            MatchSource {
                file: spec.file,
                extent: spec.extent,
                initial,
                columns
            }
        ),
        Ok(PrefixResolution::Fallback)
    ));
    projected
}

/// The union finisher also calls deduplication directly on a prebuilt source table.
fn check_deduplication(
    service: &mut impl PrefixWriterServicePort<Store>,
    scratch: &mut WorkerStorage<TestTable, Shape>,
    node: PlanNodeId,
) {
    let spec = WriteSpec {
        program: &SyntaxPrefixProgram::default(),
        node,
        shape: &test_dispatch::numeric_shape(1),
        output: &[PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)],
        child_counts: &[],
        stride: 1.into(),
        dedup: PrefixDedup::Distinct,
        validate_base_text: Presence::Absent,
        extent: NativeExtent::Own,
        file: 0.into(),
    };
    let raw = TestTable::from_rows(spec.shape, &[&[2], &[1], &[2]]);
    assert_eq!(raw.rows_as_words(), [vec![2], vec![1], vec![2]]);
    let Ok(NodeTable::Materialized(distinct)) =
        service.deduplicate_table(scratch, &spec, raw, 3.into())
    else {
        panic!("expected a distinct hit for each position")
    };
    assert_eq!(distinct.rows_as_words(), [vec![2], vec![1]]);
}

#[test]
fn bound_prefix_writer_retains_the_observer_and_distinct_policy() {
    let tree = builder::empty_tree();
    let pass = crate::run::concepts::prefix_match::factory::new(Off, tree.lookup().clone());
    let walk = crate::run::concepts::prefix_pattern_walk::factory::new(Off, pass.clone());
    let patterns = crate::run::concepts::prefix_pattern_eval::factory::new(Off, pass.clone(), walk);
    for (choice, expected) in [
        (Projection::All, &[0_u32, 1, 3, 4][..]),
        (Projection::FirstTwo, &[0_u32, 1][..]),
    ] {
        let kit = Recorder::default();
        let mut store = Store::<false>::default();
        let mut file = Context {
            dictionaries: ryo_symbols::factory::new(Off),
            rendered: BTreeMap::new(),
            dictionary: ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default()),
            bytes: Vec::new(),
        };
        let (groups, calls) = grouping::traced(choice);
        let worker = super::factory::new(kit.clone(), pass.clone(), patterns.clone(), groups);
        let bound = writer(&worker, &mut store, &mut file);
        check_projection(&bound, worker.observer(), expected);
        assert_eq!(calls.first_rows.load(Ordering::Relaxed), 1);
    }
}
fn check_projection(
    writer: &(impl GroupWorkerServicePort + ObservationServicePort<Kit = Recorder>),
    kit: &Recorder,
    expected: &[u32],
) {
    assert!(ptr::eq(writer.operation_observer(), kit));
    let shape = test_dispatch::numeric_shape(1);
    let table = TestTable::from_rows(&shape, &[&[4], &[2], &[4], &[3], &[1]]);
    let reader = table.reader();
    let mut output = Vec::new();
    let selected = grouping::project_keys(writer.row_groups(), &[reader.column(0.into())])
        .first_rows(
            &mut DistinctRows::default(),
            (0_u32..5).map(Into::into),
            &mut output,
        );
    assert_eq!(
        selected.iter().copied().map(u32::from).collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn all_kind_hits_borrow_a_single_posting_and_merge_interleaved_kinds_in_tree_order() {
    let mut tree = builder::empty_tree();
    let sink = tree.writer(4.into());
    sink.enter_node(0.into(), 0.into(), 0.into());
    sink.token(1.into(), 0.into(), 0.into(), 1.into());
    sink.token(2.into(), 0.into(), 1.into(), 2.into());
    sink.token(1.into(), 0.into(), 2.into(), 3.into());
    sink.leave_node(3.into());
    let _done = sink.finished();
    let columns = HitColumns {
        tree: tree.as_ref(),
        kind_words: &[10.into(), 11.into(), 12.into()],
        text_kinds: &[],
        field_words: &[],
    };
    let kinds = [LiteralWord(11), LiteralWord(12)];
    let KindPositions(single) = KindPositions::from((&kinds[..1], NativeExtent::Whole, &columns));
    assert!(matches!(single, Cow::Borrowed(_)));
    assert_eq!(single.as_ref(), [Position::from(1), Position::from(3)]);
    let KindPositions(both) =
        KindPositions::from((kinds.as_slice(), NativeExtent::Whole, &columns));
    assert_eq!(
        both.as_ref(),
        [Position::from(1), Position::from(2), Position::from(3)]
    );
    let all = [LiteralWord(10), LiteralWord(11), LiteralWord(12)];
    let KindPositions(merged) =
        KindPositions::from((all.as_slice(), NativeExtent::Whole, &columns));
    assert_eq!(
        merged.as_ref(),
        [
            Position::from(0),
            Position::from(1),
            Position::from(2),
            Position::from(3)
        ]
    );
}

#[test]
fn host_extent_borrows_only_the_host_part_of_a_shared_kind_posting() {
    let mut tree = builder::empty_tree();
    let sink = tree.writer(3.into());
    sink.enter_node(0.into(), 0.into(), 0.into());
    sink.token(1.into(), 0.into(), 0.into(), 1.into());
    sink.leave_node(1.into());
    let _embedded = sink.embed(
        0.into(),
        EmbeddedText {
            text: "a".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
    sink.enter_node(1.into(), 0.into(), 0.into());
    sink.leave_node(1.into());
    let _done = sink.finished();
    let columns = HitColumns {
        tree: tree.as_ref(),
        kind_words: &[10.into(), 11.into()],
        field_words: &[],
        text_kinds: &[],
    };
    let kinds = [LiteralWord(11)];
    let KindPositions(host) = KindPositions::from((kinds.as_slice(), NativeExtent::Own, &columns));
    let KindPositions(whole) =
        KindPositions::from((kinds.as_slice(), NativeExtent::Whole, &columns));
    assert!(matches!(host, Cow::Borrowed(_)));
    assert_eq!(host.as_ref(), [Position::from(1)]);
    assert_eq!(whole.as_ref(), [Position::from(1), Position::from(2)]);
    assert_eq!(host.as_ptr(), whole.as_ptr());
}

#[test]
fn refusing_projection_releases_the_source_and_unpublished_destination() {
    let tree = builder::empty_tree();
    let pass = crate::run::concepts::prefix_match::factory::new(Off, tree.lookup().clone());
    let walk = crate::run::concepts::prefix_pattern_walk::factory::new(Off, pass.clone());
    let patterns = crate::run::concepts::prefix_pattern_eval::factory::new(Off, pass.clone(), walk);
    let (groups, calls) = grouping::traced(Projection::Refuse);
    let worker = super::factory::new(Off, pass, patterns, groups);
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let mut file = Context {
        dictionaries: ryo_symbols::factory::new(Off),
        rendered: BTreeMap::new(),
        dictionary: ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default()),
        bytes: Vec::new(),
    };
    let spec = WriteSpec {
        program: &SyntaxPrefixProgram::default(),
        node: 0.into(),
        shape: &test_dispatch::numeric_shape(1),
        output: &[PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)],
        child_counts: &[],
        stride: 1.into(),
        dedup: PrefixDedup::Distinct,
        validate_base_text: Presence::Absent,
        extent: NativeExtent::Own,
        file: 0.into(),
    };
    let raw = TestTable::from_rows(spec.shape, &[&[3], &[3]]);
    let fault = writer(&worker, &mut buffers.store, &mut file)
        .deduplicate_table(&mut buffers.scratch, &spec, raw, 2.into())
        .err();
    assert_eq!(fault, Some(OperatorFault::WrongBinding));
    assert_eq!(calls.projections.load(Ordering::Relaxed), 1);
    assert_eq!(calls.first_rows.load(Ordering::Relaxed), 0);
    assert_eq!(buffers.store.pooled_tables(), 2);
}
