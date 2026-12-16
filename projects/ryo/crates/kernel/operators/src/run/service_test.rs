//! Observe the actual worker's early exits and request/file frame boundaries.
use crate::file_run::{factory as file_run, interface::FileRunServicePort as _};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::types::OperatorName;
use crate::prefix::interface::PrefixServicePort;
use crate::prefix::types::PrefixEpoch;
use crate::prepare::concepts::prefix::types::PrefixMatcherId;
use crate::prepare::types::{PreparedProgram, StepScope};
use crate::run::concepts::publication_session::interface::PublicationSessionServicePort as _;
use crate::run::interface::RunServicePort;
use crate::run::types::Publication;
use crate::run::types::WordBindingSlot;
use crate::run::types::{
    ColoringFingerprint, FrameColoring, FrameSlot, NodeTable, SlotColoring, TableHandle,
};
use crate::run_driver::interface::RunDriverServicePort;
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;
use crate::steps::types::PlanNodeId;
use crate::test_streams::all_selected;
use crate::test_tables::Store;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::worker_write::interface::WorkerWriteServicePort as _;
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::ProjectArguments, operator_catalog::types::UnionArguments,
    prepare::types::PlanInput, run::types::NodeRows,
};
use instrumentation::recording::{Recorder, Snapshot};
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::answer_write::interface::AnswerWriteServicePort as AnswerWrite;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{
    AnswerLocation, CellKind, CellWord, Count, PackedColumn, PopulationEquality, ShapeColumn,
    WordRenumbering,
};
use ryo_tree::tree_read::types::Presence;

use crate::run::concepts::node_publication::interface::NodePublicationServicePort;
use crate::run::types::FileBuffers;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::table_write::interface::TableWriteServicePort as TableWrite;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::sync::Arc;
use tables::TestTable;
use test_tables as tables;
use test_worker as builder;
use test_worker::Work;
#[cfg(test)]
#[path = "../../tests/support/file_loans/builder.rs"]
pub(crate) mod file_loans;
#[cfg(test)]
#[path = "../../tests/support/admission/builder.rs"]
pub(crate) mod test_admission;
#[cfg(test)]
#[path = "../../tests/support/dispatch/recorder.rs"]
pub(crate) mod test_dispatch;
#[cfg(test)]
#[path = "../../tests/support/feeds/builder.rs"]
pub(crate) mod test_feeds;
#[cfg(test)]
#[path = "../../tests/support/observed/fake.rs"]
pub(crate) mod test_observed;
#[cfg(test)]
#[path = "../../tests/support/operations/builder.rs"]
pub(crate) mod test_operations;
#[cfg(test)]
#[path = "../../tests/support/probes/builder.rs"]
pub(crate) mod test_probes;
#[cfg(test)]
#[path = "../../tests/support/streams/builder.rs"]
pub(crate) mod test_streams;
#[cfg(test)]
#[path = "../../tests/support/tables/fake.rs"]
pub(crate) mod test_tables;
#[cfg(test)]
#[path = "../../tests/support/run/builder.rs"]
pub(crate) mod test_worker;

/// Distinguish the selected observer from the independent matcher and merger recorders.
#[derive(Clone)]
pub(crate) struct ScanRecorder {
    /// Scope selected at worker construction.
    pub(crate) scope: &'static str,
    /// Real observations made by the worker.
    pub(crate) events: Recorder,
}

impl Instruments for ScanRecorder {
    type Start = <Recorder as Instruments>::Start;

    fn enter(&self, point: PointName) -> Self::Start {
        self.events.enter(point)
    }

    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        self.events.measure(point, operation)
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.events.outcome(point, outcome);
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        self.events.leave(start, counts);
    }
}

/// A completed operation count on the worker thread.
#[derive(Debug)]
pub(crate) struct Calls(pub(crate) &'static str, pub(crate) u64);

impl PartialEq<Calls> for Recorder {
    fn eq(&self, other: &Calls) -> bool {
        let snapshot = self.snapshot().expect("all operation scopes closed");
        snapshot
            .threads
            .get(&std::thread::current().id())
            .and_then(|thread| thread.points.get(other.0))
            .map_or(0, |point| point.calls)
            == other.1
    }
}

/// Compare a borrowed recorder with all completed calls, including attribution.
#[derive(Debug)]
pub(in crate::run) struct Recording(pub(in crate::run) Snapshot);

impl PartialEq<Recording> for Recorder {
    fn eq(&self, other: &Recording) -> bool {
        self.snapshot().as_ref() == Ok(&other.0)
    }
}

/// Project a second node from the first over the given source rows.
pub(super) fn projections(
    source_rows: &[&[u64]],
) -> Work<
    impl TreeReadServicePort + use<>,
    impl InternServicePort + use<>,
    impl RunServicePort<Store> + use<>,
> {
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("entity").into(),
        kind: CellKind::Node,
    }]);
    let table = TestTable::from_rows(&shape, source_rows);
    let call = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec![String::from("entity").into()],
    });
    let external = [PlanInput::Relation(0.into())];
    let producer = [PlanInput::Node(0.into())];
    builder::restore_graph(
        builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(&call, &external), (&call, &producer)],
        &[shape],
        vec![table],
        Off,
    )
    .unwrap()
}
#[test]
fn stop_and_gate_answer_before_the_kernel() {
    let mut stopped = projections(&[]);
    let node = 0.into();
    let result = builder::at(&mut stopped, node).unwrap();
    assert!(matches!(result, NodeTable::Empty));
    let before = stopped.worker.counts();
    assert!(matches!(
        builder::execute(&mut stopped).unwrap(),
        NodeTable::Empty
    ));
    let after = stopped.worker.counts();
    assert_eq!(u64::from(before.step_runs), 1);
    assert_eq!(u64::from(after.step_runs), 1);
    assert_eq!(u64::from(after.nodes_made), 1);

    let mut gated = projections(&[]);
    assert!(matches!(
        builder::execute(&mut gated).unwrap(),
        NodeTable::Empty
    ));
    let gated_counts = gated.worker.counts();
    assert_eq!(u64::from(gated_counts.step_runs), 2);
    assert_eq!(u64::from(gated_counts.nodes_made), 2);

    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("entity").into(),
        kind: CellKind::Node,
    }]);
    let carried = TestTable::from_rows(&shape, &[&[97]]);
    let mut seeded = projections(&[]);
    seeded.worker.seed(1.into(), carried);
    let NodeTable::Materialized(seeded_table) = builder::execute(&mut seeded).unwrap() else {
        panic!("seeded table missing")
    };
    assert_eq!(seeded_table.rows_as_words(), [vec![97]]);
    assert!(matches!(seeded.worker.rows(0.into()), NodeRows::Absent));
    assert_eq!(u64::from(seeded.worker.counts().step_runs), 0);
}

#[test]
fn only_publishing_the_first_dictionary_records_the_worker_write() {
    let kit = Recorder::default();
    let mut work = test_operations::workload(OperatorName::Project, 3, kit.clone()).unwrap();
    let worker = &mut work.worker;
    let layout = worker
        .writes()
        .prepare(&worker_shape(&[("name", CellKind::Symbol)]));
    let mut fill = worker.writes().write_filled(&layout);
    TableFill::column(&mut fill, vec![1.into(), 0.into(), 1.into()]);
    let slot = FillWriterServicePort::filled(fill).unwrap();
    let tables = ryo_table::factory::new(Off, IndexSpare::default());
    // Merely borrowing a write does not install a map or count a publication.
    assert!(matches!(
        worker.word_slot(&slot),
        WordBindingSlot::Vacant(_)
    ));
    let WordBindingSlot::Vacant(write) = worker.word_slot(&slot) else {
        panic!("unused word slot must remain vacant");
    };
    write(tables.word_map(
        WordRenumbering(&[29.into(), 53.into()]),
        tables.reserved_words(CellWord::from(99)),
    ));
    assert!(matches!(worker.word_slot(&slot), WordBindingSlot::Bound));
    assert_eq!(
        worker.as_ref().bound(&slot).rows_as_words(),
        [[53], [29], [53]]
    );
    let snapshot = kit.snapshot().expect("the production write ended");
    let point =
        &snapshot.threads[&std::thread::current().id()].points["operators.worker.bind_words"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.counts["rows_in"], 3);
}

#[test]
fn seeding_records_input_rows_and_replaces_the_request_table() {
    let kit = Recorder::default();
    let mut work = test_operations::workload(OperatorName::Project, 3, kit.clone()).unwrap();
    let shape = test_dispatch::numeric_shape(1);
    let node = work.node;
    work.worker
        .seed(node, TestTable::from_rows(&shape, &[&[8], &[13]]));
    let first = kit.snapshot().expect("the seed transfer completed");
    let first_point = &first.threads[&std::thread::current().id()].points["operators.worker.frame"];
    assert_eq!(first_point.calls, 1);
    assert_eq!(first_point.counts["rows_in"], 2);
    work.worker.ended();
    let NodeTable::Materialized(carried) = work.worker.table(node) else {
        panic!("the request table must survive the file boundary");
    };
    assert_eq!(carried.rows_as_words(), [[8], [13]]);
    work.worker
        .seed(node, TestTable::from_rows(&shape, &[&[21]]));
    let NodeTable::Materialized(replacement) = work.worker.table(node) else {
        panic!("the replacement must be visible to subsequent reads");
    };
    assert_eq!(replacement.rows_as_words(), [[21]]);
    let snapshot = kit.snapshot().expect("both seed transfers completed");
    let point = &snapshot.threads[&std::thread::current().id()].points["operators.worker.frame"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.counts["rows_in"], 3);
}

#[test]
fn request_ended_clears_the_constant_memo() {
    let mut work = projections(&[&[15], &[19]]);
    assert!(matches!(
        builder::execute(&mut work).unwrap(),
        NodeTable::Materialized(_)
    ));
    let staging = {
        let worker = &mut *work.worker.restricted_frame();
        assert!(matches!(worker.rows(0.into()), NodeRows::Absent));
        Err::<(), _>(OperatorFault::NotRun)
    };
    assert_eq!(staging, Err(OperatorFault::NotRun));
    let NodeRows::Materialized(source) = work.worker.rows(0.into()) else {
        panic!("original source missing")
    };
    assert_eq!(usize::from(source.rows()), 2);
    work.worker.ended();
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("entity").into(),
        kind: CellKind::Node,
    }]);
    work.worker
        .seed(0.into(), TestTable::from_rows(&shape, &[&[99]]));
    work.worker.protect(&[0.into()]);
    let NodeTable::Materialized(seeded) = builder::execute(&mut work).unwrap() else {
        panic!("missing projection")
    };
    assert_eq!(seeded.rows_as_words(), [vec![99]]);
    work.worker.ended();
    work.worker.request_ended();
    assert!(matches!(work.worker.rows(0.into()), NodeRows::Absent));
    let NodeTable::Materialized(rebuilt) = builder::execute(&mut work).unwrap() else {
        panic!("missing new result")
    };
    assert_eq!(rebuilt.rows_as_words(), [vec![15], vec![19]]);
}

#[test]
fn a_direct_projection_preserves_the_first_occurrence_of_each_row() {
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("entity").into(),
        kind: CellKind::Node,
    }]);
    let source = TestTable::from_rows(&shape, &[&[19], &[15], &[19]]);
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec![String::from("entity").into()],
    });
    let mut work = builder::restore(
        builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &project,
        [PlanInput::Relation(0.into())],
        &[shape],
        vec![source],
        Off,
    )
    .unwrap();
    let NodeTable::Materialized(result) = builder::execute(&mut work).unwrap() else {
        panic!("missing projection")
    };
    assert_eq!(result.rows_as_words(), [vec![19], vec![15]]);
}

#[test]
fn fill_once_per_relation_per_file() {
    let recorded = Recorder::default();
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);
    let relation = [PlanInput::Relation(0.into()), PlanInput::Relation(0.into())];
    let source = TestTable::from_rows(&shape, &[&[21], &[12], &[21]]);
    let union = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let mut work = builder::restore_graph(
        builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(&union, &relation)],
        &[shape],
        vec![source],
        recorded.clone(),
    )
    .unwrap();
    work.input.fail_next_fill = true;
    assert!(
        matches!(builder::execute(&mut work), Err(OperatorFault::Fill(message)) if message.as_ref() == "relation provider refused")
    );
    for _file in 0_i32..2_i32 {
        let NodeTable::Materialized(result) = builder::execute(&mut work).unwrap() else {
            panic!("missing union")
        };
        assert_eq!(result.rows_as_words(), [vec![21], vec![12]]);
        work.worker.ended();
    }
    let snapshot = recorded.snapshot().unwrap();
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["operators.fill"].calls, 3);
    assert_eq!(points["operators.fill"].counts["rows_out"], 6);
    assert_eq!(points["operators.kernel.union"].counts["rows_in"], 12);
}

#[test]
fn cross_file_phase_makes_no_view_and_marks_constants() {
    let mut work = projections(&[&[29], &[30]]);
    work.input.closed = true;
    let NodeTable::Materialized(result) = builder::execute(&mut work).unwrap() else {
        panic!("missing closed result")
    };
    assert_eq!(result.rows_as_words(), [vec![29], vec![30]]);
    work.worker.ended();
    assert!(matches!(
        work.worker.rows(1.into()),
        NodeRows::Materialized(_)
    ));
    assert!(matches!(
        builder::execute(&mut work).unwrap(),
        NodeTable::Materialized(_)
    ));
    assert_eq!(u64::from(work.worker.counts().step_runs), 0);
    work.worker.request_ended();
    assert!(matches!(work.worker.rows(1.into()), NodeRows::Absent));
}

#[test]
fn view_lent_unmade_then_made_once() {
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);
    let table = TestTable::from_rows(&shape, &[&[9], &[8], &[9]]);
    let base = OperatorCall::Base(0.into());
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec![String::from("id").into()],
    });
    let mut work = builder::restore_graph(
        builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[
            (&base, &[PlanInput::Relation(0.into())]),
            (&project, &[PlanInput::Node(0.into())]),
        ],
        &[shape],
        vec![table],
        Off,
    )
    .unwrap();
    let NodeTable::Materialized(result) = builder::execute(&mut work).unwrap() else {
        panic!("no projected result");
    };
    assert_eq!(result.rows_as_words(), [vec![9], vec![8]]);
    work.worker.release_frame_nodes(&[1.into()]);
    assert!(matches!(work.worker.rows(1.into()), NodeRows::Absent));
    assert!(matches!(work.worker.rows(0.into()), NodeRows::Absent));
    assert_eq!(u64::from(work.worker.counts().step_runs), 1);
    for _ in 0_i32..2_i32 {
        let NodeTable::Materialized(facts) = builder::at(&mut work, 0.into()).unwrap() else {
            panic!("no base");
        };
        assert_eq!(facts.rows_as_words(), [vec![9], vec![8], vec![9]]);
        assert_eq!(u64::from(work.worker.counts().step_runs), 2);
    }
}

mod axis;
mod axis_layout;
mod contract_timing;
mod cross_kind;
mod differential;
mod fed;
mod held_rows;
mod kinds;
mod provider;
mod relational;
mod shared_index;
mod streaming;
mod text_map;
mod tree_rows;

#[test]
fn packed_reader_exposes_the_packers_rewritten_cells() {
    let mut work = projections(&[]);
    let shape = Shape::from(vec![ShapeColumn {
        name: "name".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let original = TestTable::from_rows(&shape, &[&[2], &[5]]);
    assert_eq!(work.worker.writes().columns(&original).rows(), 2.into());
    assert!(matches!(
        work.worker.writes().pack(&original, 0.into(), []),
        Err(ryo_table::table::errors::TableError::ShapesDiffer)
    ));
    assert!(matches!(
        work.worker.writes().pack(
            &original,
            0.into(),
            [PackedColumn::Translated(vec![7.into()])]
        ),
        Err(ryo_table::table::errors::TableError::UnequalColumnLengths)
    ));
    let packed = work
        .worker
        .writes()
        .pack(&original, 0.into(), [PackedColumn::Constant(23.into())])
        .expect("one column");
    let reader = work.worker.as_ref().packed(&packed);
    assert_eq!(reader.rows(), 2.into());
    assert_eq!(reader.cell(1.into(), 0.into()), 23.into());
    assert_eq!(original.cell(1.into(), 0.into()), 5.into());
}

fn worker_shape(fields: &[(&str, CellKind)]) -> Shape {
    Shape::from(
        fields
            .iter()
            .map(|&(name, kind)| ShapeColumn {
                name: name.to_owned().into(),
                kind,
            })
            .collect::<Vec<_>>(),
    )
}

#[test]
fn worker_storage_retains_column_order_and_bind_identity() {
    let mut work = projections(&[]);
    let buffers = &mut work.worker;
    let one = buffers
        .writes()
        .prepare(&worker_shape(&[("name", CellKind::Symbol)]));
    let mut bad = buffers.writes().write_filled(&one);
    assert_eq!(bad.take().len(), 0);
    assert!(matches!(
        FillWriterServicePort::filled(bad),
        Err(ryo_table::table::errors::TableError::WrongColumnCount { .. })
    ));
    let mut filled = buffers.writes().write_filled(&one);
    TableFill::column(&mut filled, vec![1.into(), 0.into()]);
    let slot = FillWriterServicePort::filled(filled).expect("one complete column");
    let raw = buffers.as_ref().raw(&slot);
    assert_eq!(raw.cell(0.into(), 0.into()), 1.into());
    let tables = ryo_table::factory::new(Off, IndexSpare::default());
    let WordBindingSlot::Vacant(bind) = buffers.word_slot(&slot) else {
        panic!("new slot must be unbound");
    };
    bind(tables.word_map(
        WordRenumbering(&[47.into(), 31.into()]),
        tables.reserved_words(CellWord::from(99)),
    ));
    assert!(
        matches!(buffers.word_slot(&slot), WordBindingSlot::Bound),
        "the same slot is bound only once"
    );
    let mapped = buffers.as_ref().bound(&slot);
    assert_eq!(raw.cell(0.into(), 0.into()), 1.into());
    assert_eq!(
        buffers.as_ref().read(&mapped).cell(0.into(), 0.into()),
        31.into()
    );
    assert_eq!(mapped.rows_as_words(), [vec![31], vec![47]]);
    let mut normal = buffers.writes().write(&one, 1.into());
    TableWrite::row(&mut normal, &[73.into()]);
    let suffix = TableWrite::finish(normal);
    let empty = TableWrite::finish(buffers.writes().write(&one, 0.into()));
    let combined = buffers
        .writes()
        .population(&one, &[&empty, &mapped, &suffix])
        .expect("same schema");
    assert_eq!(combined.rows_as_words(), [vec![31], vec![47], vec![73]]);
    assert_eq!(
        buffers.as_ref().same_rows(&combined, &mapped),
        PopulationEquality::Different
    );
    assert_eq!(
        buffers.as_ref().same_rows(&mapped, &mapped),
        PopulationEquality::Same
    );
    let two = buffers.writes().prepare(&worker_shape(&[
        ("name", CellKind::Symbol),
        ("rank", CellKind::Number),
    ]));
    let reader = buffers.as_ref().read(&mapped);
    let opened = TableWrite::finish(buffers.frame_mut().store.write_prefix(
        &two,
        reader.width(),
        reader.rows(),
    ));
    assert_eq!(opened.rows_as_words(), Vec::<Vec<u64>>::new());
    let mut prefix = buffers
        .frame_mut()
        .store
        .write_prefix(&two, reader.width(), reader.rows());
    RowWriteServicePort::append(&mut prefix, reader.batches(), reader.rows());
    TableWrite::column(&mut prefix, vec![11.into(), 13.into()]);
    let extended = TableWrite::finish(prefix);
    assert_eq!(extended.rows_as_words(), [vec![31, 11], vec![47, 13]]);
    let _mismatch = buffers.writes().population(&one, &[&extended]).unwrap_err();
    for table in [extended, combined, empty, suffix, mapped] {
        buffers.writes().release(table);
    }
}

#[test]
fn answer_writer_preserves_each_rows_location() {
    let mut work = projections(&[]);
    let buffers = &mut work.worker;
    let three = buffers.writes().prepare(&worker_shape(&[
        ("rule", CellKind::Number),
        ("line", CellKind::Number),
        ("column", CellKind::Number),
    ]));
    let mut answers = buffers.writes().write_answers(&three, 2.into());
    answers.answer(
        vec![19.into()].into_boxed_slice(),
        AnswerLocation {
            line: 21.into(),
            column: 23.into(),
        },
    );
    answers.answer(
        vec![29.into()].into_boxed_slice(),
        AnswerLocation {
            line: 37.into(),
            column: 31.into(),
        },
    );
    let answer = AnswerWrite::finish(answers);
    assert_eq!(answer.rows_as_words(), [vec![19, 21, 23], vec![29, 37, 31]]);
    buffers.writes().release(answer);
}

mod binding_schema;
#[cfg(test)]
mod closure;
mod conformance;
#[cfg(test)]
mod graphs;
#[cfg(test)]
mod ordered_match;
#[cfg(test)]
mod render;

#[cfg(test)]
mod prepared_matching;
#[cfg(test)]
mod storage;

#[cfg(test)]
mod rewrites;

#[cfg(test)]
mod ordered_existence;

#[cfg(test)]
mod worker_contract;
mod worker_frame;

#[test]
fn slot_coloring_reuses_slots_and_clears_empty_on_release() {
    let mut work = projections(&[]);
    let buffers = &mut work.worker;
    let coloring = FrameColoring::Colored(Arc::new(SlotColoring {
        fingerprint: ColoringFingerprint(1_u64),
        node_to_slot: Box::from([FrameSlot(0_u32), FrameSlot(0_u32), FrameSlot(1_u32)]),
        slot_count: Count::from(2_usize),
    }));
    buffers.set_coloring(coloring.clone());
    assert_eq!(buffers.frame().scratch.frame.len(), 2_usize);

    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);
    let table_a = TestTable::from_rows(&shape, &[&[1]]);
    let table_b = TestTable::from_rows(&shape, &[&[2]]);

    // Node 0 writes Empty into shared FrameSlot(0); node 1 sharing FrameSlot(0) still sees Absent.
    publisher(&builder::evaluator(Off), buffers.frame_mut()).install(
        PlanNodeId::from(0_u32),
        Publication(NodeTable::Empty),
        StepScope::PerFile,
    );
    assert!(matches!(
        buffers.rows(PlanNodeId::from(0_u32)),
        NodeRows::Empty
    ));
    assert!(matches!(
        buffers.rows(PlanNodeId::from(1_u32)),
        NodeRows::Absent
    ));

    // Releasing node 0 clears Empty from FrameSlot(0); node 1 then populates FrameSlot(0).
    buffers.release_frame_nodes(&[PlanNodeId::from(0_u32)]);
    assert!(matches!(
        buffers.rows(PlanNodeId::from(0_u32)),
        NodeRows::Absent
    ));
    publisher(&builder::evaluator(Off), buffers.frame_mut()).install(
        PlanNodeId::from(1_u32),
        Publication(NodeTable::Materialized(TableHandle::Owned(table_b))),
        StepScope::PerFile,
    );
    publisher(&builder::evaluator(Off), buffers.frame_mut()).install(
        PlanNodeId::from(2_u32),
        Publication(NodeTable::Materialized(TableHandle::Owned(table_a))),
        StepScope::PerFile,
    );
    assert_eq!(buffers.frame().scratch.frame.len(), 2_usize);
    assert!(matches!(
        buffers.rows(PlanNodeId::from(1_u32)),
        NodeRows::Materialized(_)
    ));
    assert!(matches!(
        buffers.rows(PlanNodeId::from(2_u32)),
        NodeRows::Materialized(_)
    ));

    // Reinstalling the identical Arc coloring is a no-op; switching to Identity clears frame.
    buffers.set_coloring(coloring);
    assert!(matches!(
        buffers.rows(PlanNodeId::from(1_u32)),
        NodeRows::Materialized(_)
    ));
    buffers.ended();
    assert!(matches!(
        buffers.rows(PlanNodeId::from(1_u32)),
        NodeRows::Absent
    ));
    buffers.set_coloring(FrameColoring::Identity);
    assert_eq!(buffers.frame().scratch.frame.len(), 0_usize);
}

#[test]
fn slot_coloring_preserves_protected_node_and_dedups_dirty_slots() {
    let mut work = projections(&[]);
    let buffers = &mut work.worker;
    // Nodes 0 and 1 share physical FrameSlot(0).
    let coloring_a = FrameColoring::Colored(Arc::new(SlotColoring {
        fingerprint: ColoringFingerprint(7_u64),
        node_to_slot: Box::from([FrameSlot(0_u32), FrameSlot(0_u32)]),
        slot_count: Count::from(1_usize),
    }));
    buffers.set_coloring(coloring_a);

    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);

    // Case 1: protect node 0 BEFORE install, then release node 0 and install slot-mate node 1.
    buffers.protect(&[PlanNodeId::from(0_u32)]);
    publisher(&builder::evaluator(Off), buffers.frame_mut()).install(
        PlanNodeId::from(0_u32),
        Publication(NodeTable::Materialized(TableHandle::Owned(
            TestTable::from_rows(&shape, &[&[11]]),
        ))),
        StepScope::PerFile,
    );
    buffers.release_frame_nodes(&[PlanNodeId::from(0_u32)]);
    publisher(&builder::evaluator(Off), buffers.frame_mut()).install(
        PlanNodeId::from(1_u32),
        Publication(NodeTable::Materialized(TableHandle::Owned(
            TestTable::from_rows(&shape, &[&[22]]),
        ))),
        StepScope::PerFile,
    );
    let NodeTable::Materialized(n0) = buffers.table(PlanNodeId::from(0_u32)) else {
        panic!("protected node 0 was evicted by slot-mate node 1")
    };
    let NodeTable::Materialized(n1) = buffers.table(PlanNodeId::from(1_u32)) else {
        panic!("slot-mate node 1 missing")
    };
    assert_eq!(n0.rows_as_words(), [vec![11]]);
    assert_eq!(n1.rows_as_words(), [vec![22]]);

    // Releasing and re-writing slot-mate node 1 must not push duplicate FrameSlot(0) entries.
    let dirty_before = buffers.frame().scratch.frame_dirty.len();
    buffers.release_frame_nodes(&[PlanNodeId::from(1_u32)]);
    buffers.ended();
    assert_eq!(buffers.frame().scratch.frame_dirty.len(), 0_usize);
    assert!(dirty_before <= 2_usize);

    // Case 2: install node 1 into colored slot, then protect AFTER install, then overwrite with node 0.
    buffers.request_ended();
    publisher(&builder::evaluator(Off), buffers.frame_mut()).install(
        PlanNodeId::from(1_u32),
        Publication(NodeTable::Materialized(TableHandle::Owned(
            TestTable::from_rows(&shape, &[&[33]]),
        ))),
        StepScope::PerFile,
    );
    buffers.protect(&[PlanNodeId::from(1_u32)]);
    publisher(&builder::evaluator(Off), buffers.frame_mut()).install(
        PlanNodeId::from(0_u32),
        Publication(NodeTable::Materialized(TableHandle::Owned(
            TestTable::from_rows(&shape, &[&[44]]),
        ))),
        StepScope::PerFile,
    );
    let NodeTable::Materialized(n1_after) = buffers.table(PlanNodeId::from(1_u32)) else {
        panic!("post-install protected node 1 was evicted")
    };
    assert_eq!(n1_after.rows_as_words(), [vec![33]]);

    // Case 3: switching to a coloring with colliding fingerprint + slot_count but different
    // node_to_slot must NOT be treated as unchanged.
    let coloring_b = FrameColoring::Colored(Arc::new(SlotColoring {
        fingerprint: ColoringFingerprint(7_u64),
        node_to_slot: Box::from([FrameSlot(0_u32), FrameSlot(u32::MAX)]),
        slot_count: Count::from(1_usize),
    }));
    buffers.set_coloring(coloring_b);
    assert!(matches!(
        buffers.rows(PlanNodeId::from(0_u32)),
        NodeRows::Absent
    ));
}

#[test]
fn request_ended_prevents_prepared_shape_aliasing_across_programs() {
    let shape_one = Shape::from(vec![ShapeColumn {
        name: String::from("a").into(),
        kind: CellKind::Node,
    }]);
    let shape_two = Shape::from(vec![
        ShapeColumn {
            name: String::from("a").into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: String::from("b").into(),
            kind: CellKind::File,
        },
    ]);
    let project_one = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec![String::from("a").into()],
    });
    let project_two = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec![String::from("a").into(), String::from("b").into()],
    });
    let mut work_one = builder::restore(
        builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &project_one,
        [PlanInput::Relation(0.into())],
        std::slice::from_ref(&shape_one),
        vec![TestTable::from_rows(&shape_one, &[&[10]])],
        Off,
    )
    .unwrap();
    let mut work_two = builder::restore(
        builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &project_two,
        [PlanInput::Relation(0.into())],
        std::slice::from_ref(&shape_two),
        vec![TestTable::from_rows(&shape_two, &[&[20, 99]])],
        Off,
    )
    .unwrap();

    // Run program 1 (1-column PlanNodeId(0)) on shared FileBuffers.
    let NodeTable::Materialized(res_one) = builder::execute(&mut work_one).unwrap() else {
        panic!("missing program 1 output")
    };
    assert_eq!(res_one.rows_as_words(), [vec![10]]);
    assert_eq!(
        work_one.worker.frame().scratch.prepared_shapes.len(),
        1_usize
    );

    // Move the same FileBuffers to program 2 (2-column PlanNodeId(0)) across request_ended.
    work_one.worker.ended();
    work_one.worker.request_ended();
    work_two.worker = work_one.worker;
    let NodeTable::Materialized(res_two) = builder::execute(&mut work_two).unwrap() else {
        panic!("missing program 2 output")
    };
    assert_eq!(res_two.rows_as_words(), [vec![20, 99]]);
    assert_eq!(
        work_two.worker.frame().scratch.prepared_shapes.len(),
        2_usize
    );

    // Re-running program 2 after request_ended reuses cached prepared_shapes without adding duplicates.
    work_two.worker.ended();
    work_two.worker.request_ended();
    let NodeTable::Materialized(res_two_again) = builder::execute(&mut work_two).unwrap() else {
        panic!("missing second program 2 output")
    };
    assert_eq!(res_two_again.rows_as_words(), [vec![20, 99]]);
    assert_eq!(
        work_two.worker.frame().scratch.prepared_shapes.len(),
        2_usize
    );
}

/// Assemble the same worker for the baseline and fused prefix paths.
fn prefix_driver(
    prefix: impl PrefixServicePort,
    instruments: impl Instruments,
) -> impl RunDriverServicePort<Store> {
    let kernels = builder::kernels(ryo_symbols::factory::new(Off), Off);
    let functions = kernels.selected_functions().clone();
    let stops = crate::stops::factory::new(
        crate::stops::concepts::decision::factory::new(
            builder::evaluation(functions, &instruments),
            crate::stops::concepts::sets::factory::new(instruments.clone()),
            instruments.clone(),
        ),
        prefix,
        &instruments,
    );
    crate::run_driver::factory::new(
        kernels,
        stops,
        builder::evaluator(instruments.clone()),
        crate::fact_selection::factory::new(instruments.clone()),
        instruments,
    )
}

/// Pair the selected traversal policy with a fresh store for each differential run.
fn prefix_worker(
    prefix: impl PrefixServicePort,
    instruments: impl Instruments,
) -> impl RunServicePort<Store> {
    super::factory::new(
        prefix_driver(prefix, instruments.clone()),
        crate::frame_owner::factory::new(Store::<false>::default(), instruments),
    )
}

#[test]
fn executes_only_the_requested_operation_in_the_requested_frame() {
    let tree = builder::empty_tree();
    let driver = prefix_driver(builder::prefix(Off, &tree), Off);
    check(&mut super::factory::new(
        driver,
        crate::frame_owner::factory::new(Store::<false>::default(), Off),
    ));
}

fn check(service: &mut impl RunServicePort<Store>) {
    check_invalid_requests(service);
    let mut project = test_operations::workload(OperatorName::Project, 2, Off).unwrap();
    assert_eq!(
        service.prefix().has_matchers(&project.plan),
        Presence::Absent
    );
    check_selection(service, &project.plan);
    assert_eq!(
        file_run::new(service, &mut project.input, &mut project.context)
            .run(&project.plan, project.node),
        Ok(())
    );
    assert_eq!(service.counts().step_runs, 1_u64.into());
    assert_eq!(service.counts().nodes_made, 1_u64.into());
    let shape = worker_shape(&[("key", CellKind::Number), ("node", CellKind::Node)]);
    let expected = NodeTable::Materialized(TestTable::from_rows(&shape, &[&[0, 0], &[0, 1]]));
    assert_eq!(service.table(project.node), expected);
    assert_eq!(service.rows(project.node), expected);
    let projected = materialized(
        service.table(project.node),
        "projection must publish both rows",
    );
    assert_eq!(projected.rows_as_words(), [[0, 0], [0, 1]]);
    check_split_frame(service, &project.plan, project.node);
    let projection = project.node;
    let missing = NodeTable::Absent;
    assert_ne!(service.table(projection), missing);
    service.ended();
    assert_eq!(service.table(projection), missing);
    check_after_file(service, &projected);
    let request = PlanNodeId::from(4);
    let required = NodeTable::Materialized(TestTable::from_rows(&shape, &[&[5, 13]]));
    let seed = TestTable::from_rows(&shape, &[&[5, 13]]);
    assert_ne!(service.table(request), required);
    service.seed(request, seed);
    assert_eq!(service.table(request), required);
    let absent = NodeTable::Absent;
    assert_ne!(service.table(request), absent);
    service.request_ended();
    assert_eq!(service.table(request), absent);
    let mut ordered = test_operations::workload(OperatorName::AsOf, 3, Off).unwrap();
    assert_eq!(
        file_run::new(service, &mut ordered.input, &mut ordered.context).as_of_excluding(
            &ordered.plan,
            ordered.node,
            &[1.into()]
        ),
        Ok(())
    );
    let output = materialized(
        service.table(ordered.node),
        "as-of must produce a match for each retained key",
    );
    assert_eq!(output.rows_as_words(), [[0, 0], [2, 2]]);
    let local = ordered.node;
    assert_ne!(service.table(local), absent);
    service.clear_file_memo();
    assert_eq!(service.table(local), absent);
    // After explicit eviction, the same plan must include the previously excluded file.
    assert_eq!(
        file_run::new(service, &mut ordered.input, &mut ordered.context).run(&ordered.plan, local),
        Ok(())
    );
    let full = materialized(
        service.table(local),
        "as-of must include all keys after eviction",
    );
    // Only rows within a key have a defined order.
    let mut pairs = full.rows_as_words();
    pairs.sort_unstable();
    assert_eq!(pairs, [[0, 0], [1, 1], [2, 2]]);
    let released = [local];
    assert_ne!(service.table(local), absent);
    service.release_frame_nodes(&released);
    assert_eq!(service.table(local), absent);
    assert_eq!(output.rows_as_words(), [[0, 0], [2, 2]]);
}

fn check_after_file(service: &impl RunServicePort<Store>, projected: &TestTable) {
    assert_eq!(service.counts().step_runs, 0_u64.into());
    assert_eq!(
        service.frame().scratch.prefix.as_ref().unwrap().file_epoch,
        PrefixEpoch(13)
    );
    assert_eq!(projected.rows_as_words(), [[0, 0], [0, 1]]);
}

fn materialized(table: NodeTable<TestTable>, reason: &str) -> TestTable {
    let NodeTable::Materialized(result) = table else {
        panic!("{reason}")
    };
    result
}

fn check_invalid_requests(service: &mut impl RunServicePort<Store>) {
    let mut project = test_operations::workload(OperatorName::Project, 2, Off).unwrap();
    assert_eq!(
        file_run::new(service, &mut project.input, &mut project.context).as_of_excluding(
            &project.plan,
            project.node,
            &[]
        ),
        Err(OperatorFault::WrongOperation)
    );
    assert_eq!(
        file_run::new(service, &mut project.input, &mut project.context)
            .run(&project.plan, u32::MAX.into()),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(service.table(project.node), NodeTable::Absent);
    assert_eq!(service.rows(project.node), NodeTable::Absent);
}

fn check_selection(service: &mut impl RunServicePort<Store>, plan: &PreparedProgram) {
    assert_eq!(
        service.prefix().compiled_matcher_count(plan),
        0_usize.into()
    );
    assert_eq!(service.counts().step_runs, 0_u64.into());
    // Starting a selection alone must not allocate scratch for a matcher-free plan.
    assert!(service.frame().scratch.prefix.is_none());
    {
        let _selection =
            service.selection()(|_| panic!("an unopened pass cannot request an extent"));
    }
    assert!(service.frame().scratch.prefix.is_none());
    let scratch = service.frame_mut().scratch.prefix.get_or_insert_default();
    scratch.active_epoch = PrefixEpoch(3);
    scratch.active_marks = vec![PrefixEpoch(3)];
    scratch.active_list.push(PrefixMatcherId(0));
    scratch.file_epoch = PrefixEpoch(12);
    {
        let _selection =
            service.selection()(|_| panic!("an unopened pass cannot request an extent"));
    }
    let selected = service.frame().scratch.prefix.as_ref().unwrap();
    assert_eq!(selected.active_epoch, PrefixEpoch(4));
    assert_eq!(selected.active_list, []);
    assert_eq!(selected.active_marks, [PrefixEpoch(3)]);
    assert_eq!(selected.file_epoch, PrefixEpoch(12));
}

fn check_split_frame(
    service: &mut impl RunServicePort<Store>,
    program: &PreparedProgram,
    node: PlanNodeId,
) {
    let split = service.split_frame();
    assert_eq!(
        split.driver.prefix().has_matchers(program),
        Presence::Absent
    );
    let NodeRows::Materialized(rows) = NodeRows::from((&*split.buffers, node)) else {
        panic!("the split frame must contain the worker's projection")
    };
    assert_eq!(rows.cell(1.into(), 1.into()), 1.into());
}

/// Open the worker's publication session for a fixture with an opaque policy.
pub(crate) fn publisher<'a, E, S>(policy: &'a E, frame: &'a mut FileBuffers<S>) -> E::Session<'a, S>
where
    E: NodePublicationServicePort,
    S: Tables,
{
    E::Session::from((policy, frame))
}
