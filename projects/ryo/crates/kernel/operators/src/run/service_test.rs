//! Observe the actual worker's early exits and request/file frame boundaries.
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

use super::service::{counts, ended, protect, request_ended, rows, seed, with_restricted_frame};
use crate::test_streams::all_selected;
use crate::{NodeRows, NodeTable, OperatorCall, PlanInput, ProjectArguments};
use instrumentation::Off;
use ryo_table::{CellKind, Shape, ShapeColumn, StoredRead as _};
use tables::TestTable;
use test_tables as tables;
use test_worker as builder;

/// Project a second node from the first over the given source rows.
fn projections(source_rows: &[&[u64]]) -> builder::Work<Off> {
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
    let before = counts(&stopped.worker);
    assert!(matches!(
        builder::execute(&mut stopped).unwrap(),
        NodeTable::Empty
    ));
    let after = counts(&stopped.worker);
    assert_eq!(u64::from(before.step_runs), 1);
    assert_eq!(u64::from(after.step_runs), 1);
    assert_eq!(u64::from(after.nodes_made), 1);

    let mut gated = projections(&[]);
    assert!(matches!(
        builder::execute(&mut gated).unwrap(),
        NodeTable::Empty
    ));
    let gated_counts = counts(&gated.worker);
    assert_eq!(u64::from(gated_counts.step_runs), 2);
    assert_eq!(u64::from(gated_counts.nodes_made), 2);

    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("entity").into(),
        kind: CellKind::Node,
    }]);
    let carried = TestTable::from_rows(&shape, &[&[97]]);
    let mut seeded = projections(&[]);
    seed(&mut seeded.worker, 1.into(), carried);
    let NodeTable::Materialized(seeded_table) = builder::execute(&mut seeded).unwrap() else {
        panic!("seeded table missing")
    };
    assert_eq!(seeded_table.rows_as_words(), [vec![97]]);
    assert!(matches!(rows(&seeded.worker, 0.into()), NodeRows::Absent));
    assert_eq!(u64::from(counts(&seeded.worker).step_runs), 0);
}

#[test]
fn request_ended_clears_the_constant_memo() {
    let mut work = projections(&[&[15], &[19]]);
    assert!(matches!(
        builder::execute(&mut work).unwrap(),
        NodeTable::Materialized(_)
    ));
    let staging = with_restricted_frame(&mut work.worker, |worker| {
        assert!(matches!(rows(worker, 0.into()), NodeRows::Absent));
        Err::<(), _>(crate::OperatorFault::NotRun)
    });
    assert_eq!(staging, Err(crate::OperatorFault::NotRun));
    let NodeRows::Materialized(source) = rows(&work.worker, 0.into()) else {
        panic!("original source missing")
    };
    assert_eq!(usize::from(source.rows()), 2);
    ended(&mut work.worker);
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("entity").into(),
        kind: CellKind::Node,
    }]);
    seed(
        &mut work.worker,
        0.into(),
        TestTable::from_rows(&shape, &[&[99]]),
    );
    protect(&mut work.worker, &[0.into()]);
    let NodeTable::Materialized(seeded) = builder::execute(&mut work).unwrap() else {
        panic!("missing projection")
    };
    assert_eq!(seeded.rows_as_words(), [vec![99]]);
    ended(&mut work.worker);
    request_ended(&mut work.worker);
    assert!(matches!(rows(&work.worker, 0.into()), NodeRows::Absent));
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
    let recorded = instrumentation::recording::Recorder::default();
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);
    let relation = [PlanInput::Relation(0.into()), PlanInput::Relation(0.into())];
    let source = TestTable::from_rows(&shape, &[&[21], &[12], &[21]]);
    let union = OperatorCall::Union(crate::UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let mut work = builder::restore_graph(
        &[(&union, &relation)],
        &[shape],
        vec![source],
        recorded.clone(),
    )
    .unwrap();
    work.input.fail_next_fill = true;
    assert!(
        matches!(builder::execute(&mut work), Err(crate::OperatorFault::Fill(message)) if message.as_ref() == "relation provider refused")
    );
    for _file in 0_i32..2_i32 {
        let NodeTable::Materialized(result) = builder::execute(&mut work).unwrap() else {
            panic!("missing union")
        };
        assert_eq!(result.rows_as_words(), [vec![21], vec![12]]);
        ended(&mut work.worker);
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
    ended(&mut work.worker);
    assert!(matches!(
        rows(&work.worker, 1.into()),
        NodeRows::Materialized(_)
    ));
    assert!(matches!(
        builder::execute(&mut work).unwrap(),
        NodeTable::Materialized(_)
    ));
    assert_eq!(u64::from(counts(&work.worker).step_runs), 0);
    request_ended(&mut work.worker);
    assert!(matches!(rows(&work.worker, 1.into()), NodeRows::Absent));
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
    super::service::release_frame_nodes(&mut work.worker, &[1.into()]);
    assert!(matches!(rows(&work.worker, 1.into()), NodeRows::Absent));
    assert!(matches!(rows(&work.worker, 0.into()), NodeRows::Absent));
    assert_eq!(u64::from(counts(&work.worker).step_runs), 1);
    for _ in 0_i32..2_i32 {
        let NodeTable::Materialized(facts) = builder::at(&mut work, 0.into()).unwrap() else {
            panic!("no base");
        };
        assert_eq!(facts.rows_as_words(), [vec![9], vec![8], vec![9]]);
        assert_eq!(u64::from(counts(&work.worker).step_runs), 2);
    }
}

mod axis;
mod axis_layout;
mod contract_timing;
mod cross_kind;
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
fn worker_storage_retains_column_order_and_bind_identity() {
    use crate::run::service as worker;
    use ryo_table::{
        AnswerLocation, AnswerWrite, CellWord, PopulationEquality, TableFill, TableWrite,
        WordRenumbering,
        table::service::{reserved_words, word_map},
    };
    let shape = |fields: &[(&str, CellKind)]| {
        Shape::from(
            fields
                .iter()
                .map(|&(name, kind)| ShapeColumn {
                    name: name.to_owned().into(),
                    kind,
                })
                .collect::<Vec<_>>(),
        )
    };
    let mut work = projections(&[]);
    let buffers = &mut work.worker;
    let one = worker::prepare(buffers, &shape(&[("name", CellKind::Symbol)]));
    let mut bad = worker::write_filled(buffers, &one);
    assert_eq!(bad.take().len(), 0);
    assert!(matches!(
        worker::filled(buffers, bad),
        Err(ryo_table::TableError::WrongColumnCount { .. })
    ));
    let mut filled = worker::write_filled(buffers, &one);
    TableFill::column(&mut filled, vec![1.into(), 0.into()]);
    let slot = worker::filled(buffers, filled).expect("one complete column");
    let raw = worker::raw(buffers, &slot);
    assert_eq!(raw.cell(0.into(), 0.into()), 1.into());
    worker::bind_words(buffers, &slot, || {
        word_map(
            WordRenumbering(&[47.into(), 31.into()]),
            reserved_words(CellWord::from(99)),
        )
    });
    worker::bind_words(buffers, &slot, || {
        panic!("the same slot is bound only once")
    });
    let mapped = worker::bound(buffers, &slot);
    assert_eq!(raw.cell(0.into(), 0.into()), 1.into());
    assert_eq!(
        worker::read(buffers, &mapped).cell(0.into(), 0.into()),
        31.into()
    );
    assert_eq!(mapped.rows_as_words(), [vec![31], vec![47]]);
    let mut normal = worker::write(buffers, &one, 1.into());
    normal.row(&[73.into()]);
    let suffix = TableWrite::finish(normal);
    let combined = worker::population(buffers, &one, &[&mapped, &suffix]).expect("same schema");
    assert_eq!(combined.rows_as_words(), [vec![31], vec![47], vec![73]]);
    assert_eq!(
        worker::same_rows(buffers, &combined, &mapped),
        PopulationEquality::Different
    );
    assert_eq!(
        worker::same_rows(buffers, &mapped, &mapped),
        PopulationEquality::Same
    );
    let two = worker::prepare(
        buffers,
        &shape(&[("name", CellKind::Symbol), ("rank", CellKind::Number)]),
    );
    let reader = worker::read(buffers, &mapped);
    let opened = TableWrite::finish(worker::write_prefix(buffers, &two, &reader));
    assert_eq!(opened.rows_as_words(), Vec::<Vec<u64>>::new());
    let mut prefix = worker::write_prefix(buffers, &two, &reader);
    prefix.append(&reader);
    TableWrite::column(&mut prefix, vec![11.into(), 13.into()]);
    let extended = TableWrite::finish(prefix);
    assert_eq!(extended.rows_as_words(), [vec![31, 11], vec![47, 13]]);
    let _mismatch = worker::population(buffers, &one, &[&extended]).unwrap_err();
    let three = worker::prepare(
        buffers,
        &shape(&[
            ("rule", CellKind::Number),
            ("line", CellKind::Number),
            ("column", CellKind::Number),
        ]),
    );
    let mut answers = worker::write_answers(buffers, &three, 1.into());
    answers.answer(
        vec![19.into()].into_boxed_slice(),
        AnswerLocation {
            line: 21.into(),
            column: 23.into(),
        },
    );
    let answer = AnswerWrite::finish(answers);
    assert_eq!(answer.rows_as_words(), [vec![19, 21, 23]]);
    for table in [answer, extended, combined, suffix, mapped] {
        worker::release(buffers, table);
    }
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
