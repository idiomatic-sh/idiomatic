//! Observe the actual worker's early exits and request/file frame boundaries.
use super::service;
use crate::compare::service::FunctionItems;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::types::OperatorName;
use crate::prepare::types::StepScope;
use crate::run::concepts::evaluate::interface::EvaluateServicePort as _;
use crate::run::interface::RunServicePort;
use crate::run::types::{
    ColoringFingerprint, FrameColoring, FrameSlot, NodeTable, SlotColoring, TableHandle,
};
use crate::steps::types::PlanNodeId;
use crate::stops::service::StopsService;
use crate::test_streams::all_selected;
use crate::test_tables::Store;
use crate::worker_write::interface::WorkerWriteServicePort as _;
use crate::{NodeRows, OperatorCall, OperatorFault, PlanInput, ProjectArguments, UnionArguments};
use instrumentation::Off;
use instrumentation::recording::Recorder;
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
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::table_write::interface::TableWriteServicePort as TableWrite;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::sync::Arc;
use tables::TestTable;
use test_tables as tables;
use test_worker as builder;
use test_worker::Work;
#[cfg(test)]
#[path = "../../tests/support/run/admission.rs"]
pub(crate) mod test_admission;
#[cfg(test)]
#[path = "../../tests/support/run/dispatch.rs"]
pub(crate) mod test_dispatch;
#[cfg(test)]
#[path = "../../tests/support/run/feeds.rs"]
pub(crate) mod test_feeds;
#[cfg(test)]
#[path = "../../tests/support/run/observed.rs"]
pub(crate) mod test_observed;
#[cfg(test)]
#[path = "../../tests/support/run/operations.rs"]
pub(crate) mod test_operations;
#[cfg(test)]
#[path = "../../tests/support/run/probes.rs"]
pub(crate) mod test_probes;
#[cfg(test)]
#[path = "../../tests/support/run/streams.rs"]
pub(crate) mod test_streams;
#[cfg(test)]
#[path = "../../tests/support/tables/fake.rs"]
pub(crate) mod test_tables;
#[cfg(test)]
#[path = "../../tests/support/run/builder.rs"]
pub(crate) mod test_worker;

/// Project a second node from the first over the given source rows.
fn projections(
    source_rows: &[&[u64]],
) -> Work<
    impl TreeReadServicePort + use<>,
    impl InternServicePort + use<>,
    impl RunServicePort<Store> + RunServicePort<Store<true>> + use<>,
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
    let before = service::counts(&stopped.worker);
    assert!(matches!(
        builder::execute(&mut stopped).unwrap(),
        NodeTable::Empty
    ));
    let after = service::counts(&stopped.worker);
    assert_eq!(u64::from(before.step_runs), 1);
    assert_eq!(u64::from(after.step_runs), 1);
    assert_eq!(u64::from(after.nodes_made), 1);

    let mut gated = projections(&[]);
    assert!(matches!(
        builder::execute(&mut gated).unwrap(),
        NodeTable::Empty
    ));
    let gated_counts = service::counts(&gated.worker);
    assert_eq!(u64::from(gated_counts.step_runs), 2);
    assert_eq!(u64::from(gated_counts.nodes_made), 2);

    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("entity").into(),
        kind: CellKind::Node,
    }]);
    let carried = TestTable::from_rows(&shape, &[&[97]]);
    let mut seeded = projections(&[]);
    service::seed(&mut seeded.worker, 1.into(), carried);
    let NodeTable::Materialized(seeded_table) = builder::execute(&mut seeded).unwrap() else {
        panic!("seeded table missing")
    };
    assert_eq!(seeded_table.rows_as_words(), [vec![97]]);
    assert!(matches!(
        service::rows(&seeded.worker, 0.into()),
        NodeRows::Absent
    ));
    assert_eq!(u64::from(service::counts(&seeded.worker).step_runs), 0);
}

#[test]
fn request_ended_clears_the_constant_memo() {
    let mut work = projections(&[&[15], &[19]]);
    assert!(matches!(
        builder::execute(&mut work).unwrap(),
        NodeTable::Materialized(_)
    ));
    let staging = service::with_restricted_frame(&mut work.worker, |worker| {
        assert!(matches!(service::rows(worker, 0.into()), NodeRows::Absent));
        Err::<(), _>(OperatorFault::NotRun)
    });
    assert_eq!(staging, Err(OperatorFault::NotRun));
    let NodeRows::Materialized(source) = service::rows(&work.worker, 0.into()) else {
        panic!("original source missing")
    };
    assert_eq!(usize::from(source.rows()), 2);
    service::ended(&mut work.worker);
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("entity").into(),
        kind: CellKind::Node,
    }]);
    service::seed(
        &mut work.worker,
        0.into(),
        TestTable::from_rows(&shape, &[&[99]]),
    );
    service::protect(&mut work.worker, &[0.into()]);
    let NodeTable::Materialized(seeded) = builder::execute(&mut work).unwrap() else {
        panic!("missing projection")
    };
    assert_eq!(seeded.rows_as_words(), [vec![99]]);
    service::ended(&mut work.worker);
    service::request_ended(&mut work.worker);
    assert!(matches!(
        service::rows(&work.worker, 0.into()),
        NodeRows::Absent
    ));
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
        service::ended(&mut work.worker);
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
    service::ended(&mut work.worker);
    assert!(matches!(
        service::rows(&work.worker, 1.into()),
        NodeRows::Materialized(_)
    ));
    assert!(matches!(
        builder::execute(&mut work).unwrap(),
        NodeTable::Materialized(_)
    ));
    assert_eq!(u64::from(service::counts(&work.worker).step_runs), 0);
    service::request_ended(&mut work.worker);
    assert!(matches!(
        service::rows(&work.worker, 1.into()),
        NodeRows::Absent
    ));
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
    service::release_frame_nodes(&mut work.worker, &[1.into()]);
    assert!(matches!(
        service::rows(&work.worker, 1.into()),
        NodeRows::Absent
    ));
    assert!(matches!(
        service::rows(&work.worker, 0.into()),
        NodeRows::Absent
    ));
    assert_eq!(u64::from(service::counts(&work.worker).step_runs), 1);
    for _ in 0_i32..2_i32 {
        let NodeTable::Materialized(facts) = builder::at(&mut work, 0.into()).unwrap() else {
            panic!("no base");
        };
        assert_eq!(facts.rows_as_words(), [vec![9], vec![8], vec![9]]);
        assert_eq!(u64::from(service::counts(&work.worker).step_runs), 2);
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
    let raw = buffers.store.raw(&slot);
    assert_eq!(raw.cell(0.into(), 0.into()), 1.into());
    let tables = ryo_table::factory::new(Off, IndexSpare::default());
    service::bind_words(buffers, &slot, || {
        tables.word_map(
            WordRenumbering(&[47.into(), 31.into()]),
            tables.reserved_words(CellWord::from(99)),
        )
    });
    service::bind_words(buffers, &slot, || {
        panic!("the same slot is bound only once")
    });
    let mapped = buffers.store.bound(&slot);
    assert_eq!(raw.cell(0.into(), 0.into()), 1.into());
    assert_eq!(
        buffers.store.read(&mapped).cell(0.into(), 0.into()),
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
        buffers.store.same_rows(&combined, &mapped),
        PopulationEquality::Different
    );
    assert_eq!(
        buffers.store.same_rows(&mapped, &mapped),
        PopulationEquality::Same
    );
    let two = buffers.writes().prepare(&worker_shape(&[
        ("name", CellKind::Symbol),
        ("rank", CellKind::Number),
    ]));
    let reader = buffers.store.read(&mapped);
    let opened = TableWrite::finish(buffers.store.write_prefix(
        &two,
        reader.width(),
        reader.rows(),
    ));
    assert_eq!(opened.rows_as_words(), Vec::<Vec<u64>>::new());
    let mut prefix = buffers
        .store
        .write_prefix(&two, reader.width(), reader.rows());
    RowWriteServicePort::append(&mut prefix, &reader);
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

#[test]
fn slot_coloring_reuses_slots_and_clears_empty_on_release() {
    let mut work = projections(&[]);
    let buffers = &mut work.worker;
    let coloring = FrameColoring::Colored(Arc::new(SlotColoring {
        fingerprint: ColoringFingerprint(1_u64),
        node_to_slot: Box::from([FrameSlot(0_u32), FrameSlot(0_u32), FrameSlot(1_u32)]),
        slot_count: Count::from(2_usize),
    }));
    service::set_coloring(buffers, coloring.clone());
    assert_eq!(buffers.scratch.frame.len(), 2_usize);

    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);
    let table_a = TestTable::from_rows(&shape, &[&[1]]);
    let table_b = TestTable::from_rows(&shape, &[&[2]]);

    // Node 0 writes Empty into shared FrameSlot(0); node 1 sharing FrameSlot(0) still sees Absent.
    crate::run::concepts::evaluate::factory::new(Off).install(
        buffers,
        PlanNodeId::from(0_u32),
        NodeTable::Empty,
        StepScope::PerFile,
    );
    assert!(matches!(
        service::rows(buffers, PlanNodeId::from(0_u32)),
        NodeRows::Empty
    ));
    assert!(matches!(
        service::rows(buffers, PlanNodeId::from(1_u32)),
        NodeRows::Absent
    ));

    // Releasing node 0 clears Empty from FrameSlot(0); node 1 then populates FrameSlot(0).
    service::release_frame_nodes(buffers, &[PlanNodeId::from(0_u32)]);
    assert!(matches!(
        service::rows(buffers, PlanNodeId::from(0_u32)),
        NodeRows::Absent
    ));
    crate::run::concepts::evaluate::factory::new(Off).install(
        buffers,
        PlanNodeId::from(1_u32),
        NodeTable::Materialized(TableHandle::Owned(table_b)),
        StepScope::PerFile,
    );
    crate::run::concepts::evaluate::factory::new(Off).install(
        buffers,
        PlanNodeId::from(2_u32),
        NodeTable::Materialized(TableHandle::Owned(table_a)),
        StepScope::PerFile,
    );
    assert_eq!(buffers.scratch.frame.len(), 2_usize);
    assert!(matches!(
        service::rows(buffers, PlanNodeId::from(1_u32)),
        NodeRows::Materialized(_)
    ));
    assert!(matches!(
        service::rows(buffers, PlanNodeId::from(2_u32)),
        NodeRows::Materialized(_)
    ));

    // Reinstalling the identical Arc coloring is a no-op; switching to Identity clears frame.
    service::set_coloring(buffers, coloring);
    assert!(matches!(
        service::rows(buffers, PlanNodeId::from(1_u32)),
        NodeRows::Materialized(_)
    ));
    service::ended(buffers);
    assert!(matches!(
        service::rows(buffers, PlanNodeId::from(1_u32)),
        NodeRows::Absent
    ));
    service::set_coloring(buffers, FrameColoring::Identity);
    assert_eq!(buffers.scratch.frame.len(), 0_usize);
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
    service::set_coloring(buffers, coloring_a);

    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);

    // Case 1: protect node 0 BEFORE install, then release node 0 and install slot-mate node 1.
    service::protect(buffers, &[PlanNodeId::from(0_u32)]);
    crate::run::concepts::evaluate::factory::new(Off).install(
        buffers,
        PlanNodeId::from(0_u32),
        NodeTable::Materialized(TableHandle::Owned(TestTable::from_rows(&shape, &[&[11]]))),
        StepScope::PerFile,
    );
    service::release_frame_nodes(buffers, &[PlanNodeId::from(0_u32)]);
    crate::run::concepts::evaluate::factory::new(Off).install(
        buffers,
        PlanNodeId::from(1_u32),
        NodeTable::Materialized(TableHandle::Owned(TestTable::from_rows(&shape, &[&[22]]))),
        StepScope::PerFile,
    );
    let NodeTable::Materialized(n0) = service::table(buffers, PlanNodeId::from(0_u32)) else {
        panic!("protected node 0 was evicted by slot-mate node 1")
    };
    let NodeTable::Materialized(n1) = service::table(buffers, PlanNodeId::from(1_u32)) else {
        panic!("slot-mate node 1 missing")
    };
    assert_eq!(n0.rows_as_words(), [vec![11]]);
    assert_eq!(n1.rows_as_words(), [vec![22]]);

    // Releasing and re-writing slot-mate node 1 must not push duplicate FrameSlot(0) entries.
    let dirty_before = buffers.scratch.frame_dirty.len();
    service::release_frame_nodes(buffers, &[PlanNodeId::from(1_u32)]);
    service::ended(buffers);
    assert_eq!(buffers.scratch.frame_dirty.len(), 0_usize);
    assert!(dirty_before <= 2_usize);

    // Case 2: install node 1 into colored slot, then protect AFTER install, then overwrite with node 0.
    service::request_ended(buffers);
    crate::run::concepts::evaluate::factory::new(Off).install(
        buffers,
        PlanNodeId::from(1_u32),
        NodeTable::Materialized(TableHandle::Owned(TestTable::from_rows(&shape, &[&[33]]))),
        StepScope::PerFile,
    );
    service::protect(buffers, &[PlanNodeId::from(1_u32)]);
    crate::run::concepts::evaluate::factory::new(Off).install(
        buffers,
        PlanNodeId::from(0_u32),
        NodeTable::Materialized(TableHandle::Owned(TestTable::from_rows(&shape, &[&[44]]))),
        StepScope::PerFile,
    );
    let NodeTable::Materialized(n1_after) = service::table(buffers, PlanNodeId::from(1_u32)) else {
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
    service::set_coloring(buffers, coloring_b);
    assert!(matches!(
        service::rows(buffers, PlanNodeId::from(0_u32)),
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
    assert_eq!(work_one.worker.scratch.prepared_shapes.len(), 1_usize);

    // Move the same FileBuffers to program 2 (2-column PlanNodeId(0)) across request_ended.
    service::ended(&mut work_one.worker);
    service::request_ended(&mut work_one.worker);
    work_two.worker = work_one.worker;
    let NodeTable::Materialized(res_two) = builder::execute(&mut work_two).unwrap() else {
        panic!("missing program 2 output")
    };
    assert_eq!(res_two.rows_as_words(), [vec![20, 99]]);
    assert_eq!(work_two.worker.scratch.prepared_shapes.len(), 2_usize);

    // Re-running program 2 after request_ended reuses cached prepared_shapes without adding duplicates.
    service::ended(&mut work_two.worker);
    service::request_ended(&mut work_two.worker);
    let NodeTable::Materialized(res_two_again) = builder::execute(&mut work_two).unwrap() else {
        panic!("missing second program 2 output")
    };
    assert_eq!(res_two_again.rows_as_words(), [vec![20, 99]]);
    assert_eq!(work_two.worker.scratch.prepared_shapes.len(), 2_usize);
}

#[test]
fn executes_only_the_requested_operation_in_the_requested_frame() {
    let tree = builder::empty_tree();
    let kernels = builder::kernels(ryo_symbols::factory::new(Off), Off);
    let stops = StopsService::new(FunctionItems::all(), builder::prefix(Off, &tree), Off);
    check_run(&super::factory::new::<Store, Store<true>, _, _, _>(
        kernels, stops, Off,
    ));
}

fn check_run(service: &impl RunServicePort<Store>) {
    let mut project = test_operations::workload(OperatorName::Project, 2, Off).unwrap();
    assert_eq!(
        service.as_of_excluding(
            &project.plan,
            project.node,
            &[],
            &mut project.worker,
            &mut project.input,
            &mut project.context
        ),
        Err(OperatorFault::WrongOperation)
    );
    assert_eq!(
        service.run(
            &project.plan,
            u32::MAX.into(),
            &mut project.worker,
            &mut project.input,
            &mut project.context
        ),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(u64::from(service::counts(&project.worker).step_runs), 0);
    assert_eq!(
        service.run(
            &project.plan,
            project.node,
            &mut project.worker,
            &mut project.input,
            &mut project.context
        ),
        Ok(())
    );
    assert_eq!(u64::from(service::counts(&project.worker).step_runs), 1);
    let mut ordered = test_operations::workload(OperatorName::AsOf, 3, Off).unwrap();
    assert_eq!(
        service.as_of_excluding(
            &ordered.plan,
            ordered.node,
            &[1.into()],
            &mut ordered.worker,
            &mut ordered.input,
            &mut ordered.context
        ),
        Ok(())
    );
    let NodeTable::Materialized(output) = service::table(&ordered.worker, ordered.node) else {
        panic!("as-of must produce a match for each retained key")
    };
    assert_eq!(output.rows_as_words(), [[0, 0], [2, 2]]);
}
