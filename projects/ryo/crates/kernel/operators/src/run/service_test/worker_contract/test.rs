//! Compare the ordinary worker with an independent, always-proceeding stop policy.
#![cfg(test)]
use crate::run::service as run;
use crate::test_dispatch::Proceed;
use crate::test_tables::{PORTS, PortCall, Store, TestTable};
use crate::test_worker::Inputs;
use crate::worker_write::interface::WorkerWriteServicePort as _;
use crate::{
    AntijoinArguments, AsOfArguments, AsOfBound, FileBuffers, Gate, NodeTable, OperatorCall,
    OperatorCatalog as _, OperatorCatalogService, OperatorFault, OperatorItems, OperatorName,
    OutputColumn, PlanInput, RunServicePort as _, Side, UnionArguments, test_operations,
    test_worker,
};
use instrumentation::Off;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::tables::types::WorkerShare;
use std::collections::HashSet;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;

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
    let catalog = OperatorCatalogService::new(OperatorItems::all(), Off);
    let mut checked = HashSet::new();
    for call in test_operations::calls() {
        let name = catalog.name(&call);
        assert!(checked.insert(name));
        for count in [0, 3] {
            let mut normal = test_operations::workload(name, count, Off)?;
            let mut other = test_operations::workload(name, count, Off)?;
            let expected = published(test_worker::execute(&mut normal)?)?;
            let driver = crate::run::factory::new::<
                crate::test_tables::Store,
                crate::test_tables::Store<true>,
                _,
                _,
                _,
            >(
                test_worker::kernels(ryo_symbols::factory::new(Off), Off),
                Proceed(crate::builder::prefix(Off, &other.input.tree)),
                Off,
            );
            // The bound lookup and policy survive a file boundary. Row buffers must reset.
            for pass in 0_u8..2 {
                driver.run(
                    &other.plan,
                    other.node,
                    &mut other.worker,
                    &mut other.input,
                    &mut other.context,
                )?;
                let alternate = published(crate::run::service::table(&other.worker, other.node))?;
                assert_eq!(
                    alternate, expected,
                    "{name:?} receiving {count} rows on pass {pass}"
                );
                crate::run::service::ended(&mut other.worker);
            }
        }
    }
    assert_eq!(checked.len(), 34);
    Ok(())
}

/// Each required input is empty in turn while every other physical input remains populated.
#[test]
fn each_required_input_can_empty_the_operator() -> Result<(), OperatorFault> {
    let catalog = OperatorCatalogService::new(OperatorItems::all(), Off);
    let mut seen = HashSet::new();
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
            let driver = crate::run::factory::new::<
                crate::test_tables::Store,
                crate::test_tables::Store<true>,
                _,
                _,
                _,
            >(
                test_worker::kernels(ryo_symbols::factory::new(Off), Off),
                Proceed(crate::builder::prefix(Off, &work.input.tree)),
                Off,
            );
            driver.run(
                &work.plan,
                work.node,
                &mut work.worker,
                &mut work.input,
                &mut work.context,
            )?;
            assert_eq!(
                published(crate::run::service::table(&work.worker, work.node))?,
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
    struct Factory(Mutex<Vec<ThreadId>>);
    impl TablesServicePort for Factory {
        type Store = Store;
        fn packed<'a>(&self, packed: &'a TestTable) -> impl StoredReadServicePort + 'a + use<'a>
        where
            Self: 'a,
        {
            packed.reader()
        }
        fn worker(&self, share: WorkerShare) -> Store {
            assert_eq!(usize::from(share.0), 1);
            self.0.lock().unwrap().push(std::thread::current().id());
            Store::<false>::default()
        }
    }
    let factory = Factory::default();
    let caller = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let mut work = test_operations::workload(OperatorName::Project, 3, Off).unwrap();
                work.worker =
                    FileBuffers::from(TablesServicePort::worker(&factory, WorkerShare(1.into())));
                let NodeTable::Materialized(result) = test_worker::execute(&mut work).unwrap()
                else {
                    panic!("projected rows were not published")
                };
                assert_eq!(result.rows_as_words(), [[0, 0], [0, 1], [1, 2]]);
                let retained = Arc::downgrade(result.as_ref());
                drop(result);
                assert!(retained.upgrade().is_some());
                drop(work.worker);
                assert!(retained.upgrade().is_none());
                std::thread::current().id()
            })
            .join()
            .unwrap()
    });
    assert_eq!(*factory.0.lock().unwrap(), [caller]);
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
    let union = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let combined = crate::test_dispatch::hosted_rowset(
        &union,
        &[(1, &[&[7], &[2], &[7]]), (1, &[&[2], &[9]])],
    )?;
    assert_eq!(combined, [[7], [2], [9]]);
    let anti = OperatorCall::Antijoin(AntijoinArguments {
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
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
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
    let scoped = crate::run::service::with_restricted_frame(&mut work.worker, |buffers| {
        work.driver.as_of_excluding(
            &work.plan,
            0.into(),
            &[4.into()],
            buffers,
            &mut work.input,
            &mut work.context,
        )?;
        assert_eq!(
            published(crate::run::service::table(buffers, 0.into()))?,
            [[9, 91]]
        );
        work.driver.run(
            &work.plan,
            work.node,
            buffers,
            &mut work.input,
            &mut work.context,
        )?;
        published(crate::run::service::table(buffers, work.node))
    })?;
    assert_eq!(scoped, [[91]]);
    assert!(matches!(
        crate::run::service::table(&work.worker, work.node),
        NodeTable::Absent
    ));
    let mut complete = published(test_worker::execute(&mut work)?)?;
    complete.sort();
    assert_eq!(complete, [[41], [91]]);
    Ok(())
}

/// Count the actual store port for each independently allocated physical relation.
#[test]
fn crossings_per_kernel_run() -> Result<(), OperatorFault> {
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
                identities.push(Arc::as_ptr(input.as_ref()).addr());
            }
            let mut buffers = FileBuffers::from(Store::<true>::default());
            let mut inputs = Inputs::<_, true>::from(work.input);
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
                let _rows = published(crate::run::service::table(&buffers, work.node))?;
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
                crate::run::service::ended(&mut buffers);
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
    work.worker.writes().release(output.clone());
    assert_eq!(
        published(crate::run::service::table(&work.worker, work.node)).unwrap(),
        [[0, 0], [0, 1], [1, 2]]
    );
    crate::run::service::ended(&mut work.worker);
    assert!(matches!(
        crate::run::service::rows(&work.worker, 0.into()),
        crate::NodeRows::Absent
    ));
    assert_eq!(output.rows_as_words(), [[0, 0], [0, 1], [1, 2]]);
}

/// A failed restricted run must return only its own output and restore the borrowed normal frame.
#[test]
fn unwinding_a_restricted_frame_keeps_the_original_loan_and_recycles_its_temporary()
-> Result<(), OperatorFault> {
    let mut work = test_operations::workload(OperatorName::Project, 3, Off)?;
    let NodeTable::Materialized(loan) = test_worker::execute(&mut work)? else {
        panic!("expected projected rows");
    };
    let mut temporary = None;
    let failure = std::panic::catch_unwind(AssertUnwindSafe(|| {
        run::with_restricted_frame(&mut work.worker, |buffers| {
            work.driver
                .run(
                    &work.plan,
                    work.node,
                    buffers,
                    &mut work.input,
                    &mut work.context,
                )
                .unwrap();
            let NodeTable::Materialized(owned) = run::table(buffers, work.node) else {
                panic!("expected temporary projected rows");
            };
            assert!(!Arc::ptr_eq(loan.as_ref(), owned.as_ref()));
            temporary = Some(Arc::as_ptr(owned.as_ref()).addr());
            panic!("restricted consumer failed");
        });
    }))
    .unwrap_err();
    assert_eq!(
        failure.downcast_ref::<&str>(),
        Some(&"restricted consumer failed")
    );
    let NodeTable::Materialized(restored) = run::table(&work.worker, work.node) else {
        panic!("expected the prior frame after unwinding");
    };
    assert!(Arc::ptr_eq(loan.as_ref(), restored.as_ref()));
    assert_eq!(restored.rows_as_words(), [[0, 0], [0, 1], [1, 2]]);
    let recycled = temporary.unwrap();
    assert!(
        work.worker
            .store
            .pooled_addresses()
            .any(|addr| addr == recycled)
    );
    let next = run::with_restricted_frame(&mut work.worker, |buffers| {
        work.driver.run(
            &work.plan,
            work.node,
            buffers,
            &mut work.input,
            &mut work.context,
        )?;
        Ok::<_, OperatorFault>(run::table(buffers, work.node))
    })?;
    let NodeTable::Materialized(next) = next else {
        panic!("expected a second temporary");
    };
    assert_eq!(Arc::as_ptr(next.as_ref()).addr(), recycled);
    assert_eq!(next.rows_as_words(), loan.rows_as_words());
    Ok(())
}
