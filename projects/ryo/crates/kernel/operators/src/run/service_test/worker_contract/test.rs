//! Compare the ordinary worker with an independent, always-proceeding stop policy.
#![cfg(test)]
use crate::run::interface::{WorkerFactory, WorkerFrame as _, WorkerResults as _};
use crate::{
    Gate, NodeTable, OperatorCatalog as _, OperatorCatalogService, OperatorFault, OperatorName,
    Run as _, RunService, test_operations,
    test_tables::{Store, TestTable},
    test_worker,
};
use instrumentation::Off;
use ryo_table::WorkerShare;

use crate::test_dispatch::Proceed;

/// A known empty and an empty physical table have the same published rows.
fn published(table: NodeTable<TestTable>) -> Result<Vec<Vec<u64>>, OperatorFault> {
    match table {
        NodeTable::Absent => Err(OperatorFault::NotRun),
        NodeTable::Empty => Ok(Vec::new()),
        NodeTable::Materialized(table) => Ok(table.rows_as_words()),
    }
}

#[test]
fn proceeding_stops_keep_findings() -> Result<(), OperatorFault> {
    let catalog = OperatorCatalogService::new(crate::OperatorItems::all(), Off);
    let driver = RunService::new(test_worker::kernels(Off), Proceed, Off);
    let mut checked = std::collections::HashSet::new();
    for call in test_operations::calls() {
        let name = catalog.name(&call);
        assert!(checked.insert(name));
        for count in [0, 3] {
            let mut normal = test_operations::workload(name, count, Off)?;
            let mut other = test_operations::workload(name, count, Off)?;
            let expected = published(test_worker::execute(&mut normal)?)?;
            driver.run(
                &other.plan,
                other.node,
                &mut other.worker,
                &mut other.input,
                &mut other.context,
            )?;
            let alternate = published(other.worker.table(other.node))?;
            assert_eq!(alternate, expected, "{name:?} receiving {count} rows");
        }
    }
    assert_eq!(checked.len(), 34);
    Ok(())
}

/// Each required input is empty in turn while every other physical input remains populated.
#[test]
fn each_required_input_can_empty_the_operator() -> Result<(), OperatorFault> {
    let catalog = OperatorCatalogService::new(crate::OperatorItems::all(), Off);
    let driver = RunService::new(test_worker::kernels(Off), Proceed, Off);
    let mut seen = std::collections::HashSet::new();
    for call in test_operations::calls() {
        let name = catalog.name(&call);
        let registered = test_operations::workload(name, 3, Off)?;
        let empties: Vec<Vec<_>> =
            match crate::prepare::service::gate(&registered.plan, registered.node) {
                Gate::Always => {
                    assert_eq!(name, OperatorName::Rows);
                    continue;
                }
                Gate::AllOf(set) => set
                    .0
                    .iter()
                    .copied()
                    .map(|n| vec![usize::from(n)])
                    .collect(),
                Gate::AnyOf(set) => vec![set.0.iter().copied().map(usize::from).collect()],
            };
        assert!(!empties.is_empty(), "{name:?}");
        assert!(seen.insert(name));
        for inputs in empties {
            let mut work = test_operations::workload(name, 3, Off)?;
            for index in &inputs {
                work.input.tables[*index] = TestTable::from_rows(&test_operations::schema(), &[]);
            }
            driver.run(
                &work.plan,
                work.node,
                &mut work.worker,
                &mut work.input,
                &mut work.context,
            )?;
            assert_eq!(
                published(work.worker.table(work.node))?,
                Vec::<Vec<u64>>::new(),
                "{name:?} input {inputs:?}"
            );
        }
    }
    assert_eq!(seen.len(), 33);
    Ok(())
}

/// The creating thread owns the only store, and dropping its buffers releases the last table handle.
#[test]
fn file_buffers_keep_their_tables_on_the_worker() {
    #[derive(Default)]
    struct Factory(std::sync::Arc<std::sync::Mutex<Vec<std::thread::ThreadId>>>);
    impl ryo_table::StoreFactory for Factory {
        type Store = Store;
        fn worker(&self, share: WorkerShare) -> Store {
            assert_eq!(usize::from(share.0), 1);
            self.0.lock().unwrap().push(std::thread::current().id());
            Store::<false>::default()
        }
    }
    let threads = std::sync::Arc::default();
    let recorder = instrumentation::recording::Recorder::default();
    let factory = crate::run::service::WorkerStores::new(
        Factory(std::sync::Arc::clone(&threads)),
        recorder.clone(),
    );
    let caller = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let mut work = test_operations::workload(OperatorName::Project, 3, Off).unwrap();
                work.worker = factory.open(WorkerShare(1.into()));
                let NodeTable::Materialized(result) = test_worker::execute(&mut work).unwrap()
                else {
                    panic!("projected rows were not published")
                };
                assert_eq!(result.rows_as_words(), [[0, 0], [0, 1], [1, 2]]);
                let retained = std::sync::Arc::downgrade(result.as_ref());
                drop(result);
                assert!(retained.upgrade().is_some());
                drop(work.worker);
                assert!(retained.upgrade().is_none());
                std::thread::current().id()
            })
            .join()
            .unwrap()
    });
    assert_eq!(*threads.lock().unwrap(), [caller]);
    let observed = recorder.snapshot().unwrap();
    assert_eq!(
        observed.threads[&caller].points["ryo_operators::run::service::open"].calls,
        1
    );
}

/// Run the three historical switchable operations in fresh processes against the same row oracles.
#[test]
fn retired_environment_switches_leave_the_worker_results_unchanged() {
    crate::test_dispatch::verify_worker_switches(
        "run::service_test::worker_contract::test::the_three_switchable_operations_preserve_their_rows",
    );
}

/// Independent ordered row populations for the three operations that once had alternate engines.
#[test]
fn the_three_switchable_operations_preserve_their_rows() -> Result<(), OperatorFault> {
    let selected = crate::test_dispatch::hosted_rowset(
        &crate::test_streams::all_selected(),
        &[(1, &[&[7], &[2], &[7]])],
    )?;
    assert_eq!(selected, [[7], [2], [7]]);
    let union = crate::OperatorCall::Union(crate::UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let combined = crate::test_dispatch::hosted_rowset(
        &union,
        &[(1, &[&[7], &[2], &[7]]), (1, &[&[2], &[9]])],
    )?;
    assert_eq!(combined, [[7], [2], [9]]);
    let anti = crate::OperatorCall::Antijoin(crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["0".to_owned().into()],
        right_on: vec!["0".to_owned().into()],
    });
    let unmatched = crate::test_dispatch::hosted_rowset(
        &anti,
        &[(1, &[&[7], &[2], &[7]]), (1, &[&[2], &[9]])],
    )?;
    assert_eq!(unmatched, [[7], [7]]);
    Ok(())
}

/// Excluding a file happens before nearest selection; a later projection only sees the scoped table.
#[test]
fn restricted_as_of_before_nearest() -> Result<(), OperatorFault> {
    use crate::{AsOfArguments, AsOfBound, OperatorCall, OutputColumn, PlanInput, Side};
    use ryo_table::{CellKind, Shape, ShapeColumn};
    let shape = Shape::from(
        [
            ("file", CellKind::File),
            ("pos", CellKind::Number),
            ("value", CellKind::Number),
        ]
        .map(|(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .to_vec(),
    );
    let as_of = OperatorCall::AsOf(AsOfArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["file".to_owned().into()],
        right_on: vec!["file".to_owned().into()],
        left_order: "pos".to_owned().into(),
        right_order: "pos".to_owned().into(),
        bound: AsOfBound::AtOrBefore,
        output: vec![
            OutputColumn {
                name: "home".to_owned().into(),
                side: Side::Left,
                column: "file".to_owned().into(),
            },
            OutputColumn {
                name: "picked".to_owned().into(),
                side: Side::Right,
                column: "value".to_owned().into(),
            },
        ],
    });
    let mut work = test_worker::restore_graph(
        &[
            (
                &as_of,
                &[PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
            ),
            (
                &crate::test_streams::project(&["picked"]),
                &[PlanInput::Node(0.into())],
            ),
        ],
        &[shape.clone(), shape.clone()],
        vec![
            TestTable::from_rows(&shape, &[&[4, 10, 100], &[9, 10, 200]]),
            TestTable::from_rows(
                &shape,
                &[&[4, 9, 41], &[4, 7, 40], &[9, 5, 91], &[9, 2, 90]],
            ),
        ],
        Off,
    )?;
    // Keep the as-of result visible to the downstream project, exactly as the caller does.
    let scoped = work.worker.with_restricted_frame(|buffers| {
        work.driver.as_of_excluding(
            &work.plan,
            0.into(),
            &[4.into()],
            buffers,
            &mut work.input,
            &mut work.context,
        )?;
        assert_eq!(published(buffers.table(0.into()))?, [[9, 91]]);
        work.driver.run(
            &work.plan,
            work.node,
            buffers,
            &mut work.input,
            &mut work.context,
        )?;
        published(buffers.table(work.node))
    })?;
    assert_eq!(scoped, [[91]]);
    assert!(matches!(work.worker.table(work.node), NodeTable::Absent));
    let mut complete = published(test_worker::execute(&mut work)?)?;
    complete.sort();
    assert_eq!(complete, [[41], [91]]);
    Ok(())
}

/// Count the actual store port for each independently allocated physical relation.
#[test]
fn crossings_per_kernel_run() -> Result<(), OperatorFault> {
    use crate::test_tables::{PORTS, PortCall};
    for name in [
        OperatorName::Project,
        OperatorName::Union,
        OperatorName::OrderedMatch,
    ] {
        for size in [3, 12] {
            let mut work = test_operations::workload(name, size, Off)?;
            let mut identities = Vec::new();
            for input in &mut work.input.tables {
                let materialized = input.rows_as_words();
                let rows: Vec<_> = materialized.iter().map(Vec::as_slice).collect();
                *input = TestTable::from_rows(&test_operations::schema(), &rows);
                identities.push(std::sync::Arc::as_ptr(input.as_ref()).addr());
            }
            let mut buffers = WorkerFactory::open(&Store::<true>::default(), WorkerShare(1.into()));
            let mut inputs = test_worker::Inputs::<true>::from(work.input);
            for first in [true, false] {
                let _previous = PORTS.replace(Some(Vec::new()));
                let result = work.driver.run(
                    &work.plan,
                    work.node,
                    &mut buffers,
                    &mut inputs,
                    &mut work.context,
                );
                let crossings = PORTS.take().expect("started table-port trace");
                result?;
                let _rows = published(buffers.table(work.node))?;
                for address in &identities {
                    assert_eq!(
                        crossings
                            .iter()
                            .filter(|call| **call == PortCall::Read(*address))
                            .count(),
                        1,
                        "{name:?} at {size} rows: {crossings:?}"
                    );
                    assert!(
                        !crossings.contains(&PortCall::Cell(*address)),
                        "{name:?} crossed the table per cell"
                    );
                }
                assert_eq!(
                    crossings
                        .iter()
                        .filter(|call| **call == PortCall::Prepare)
                        .count(),
                    usize::from(first),
                    "{name:?} prepares its output once"
                );
                buffers.ended();
            }
        }
    }
    Ok(())
}

/// The worker facade releases its internal reference while the caller keeps the returned table.
#[test]
fn ending_the_file_releases_its_node_and_keeps_the_returned_table_readable() {
    let mut work =
        test_operations::workload(OperatorName::Project, 3, Off).expect("admitted project");
    let NodeTable::Materialized(output) =
        test_worker::execute(&mut work).expect("prepared project executes")
    else {
        panic!("three source rows produce three projected rows");
    };
    work.worker.ended();
    assert!(matches!(
        work.worker.rows(0.into()),
        crate::NodeRows::Absent
    ));
    assert_eq!(output.rows_as_words(), [[0, 0], [0, 1], [1, 2]]);
}

/// Publication must recycle a zero-row handle and retain an actual result until replacement.
#[test]
fn publication_recycles_empty_tables_and_drops_a_replaced_result() {
    use crate::run::interface::{Publication as _, WorkerTables as _};
    use ryo_table::TableWrite as _;
    use ryo_table::{CellKind, Shape, ShapeColumn};
    let mut work = test_operations::workload(OperatorName::Project, 2, Off).unwrap();
    let mut evaluation = crate::kernels::types::Evaluation {
        driver: &work.driver,
        program: &work.plan,
        node: work.node,
        buffers: &mut work.worker,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: &[const { std::cell::OnceCell::new() }; 2],
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("key").into(),
        kind: CellKind::Number,
    }]);
    let empty = TestTable::from_rows(&shape, &[]);
    let released = std::sync::Arc::as_ptr(empty.as_ref());
    evaluation.publish(empty);
    assert!(matches!(evaluation.output, NodeTable::Empty));
    let recycled = evaluation.buffers.write(&shape, 1.into()).finish();
    assert_eq!(released, std::sync::Arc::as_ptr(recycled.as_ref()));
    let value = TestTable::from_rows(&shape, &[&[11]]);
    let retained = std::sync::Arc::downgrade(value.as_ref());
    evaluation.publish_optional(Some(value));
    assert!(matches!(evaluation.output, NodeTable::Materialized(_)));
    assert!(retained.upgrade().is_some());
    evaluation.publish_optional(None);
    assert!(matches!(evaluation.output, NodeTable::Empty));
    assert!(retained.upgrade().is_none());
}
