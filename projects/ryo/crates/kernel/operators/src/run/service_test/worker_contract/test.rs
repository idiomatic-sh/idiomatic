//! Compare the ordinary worker with an independent, always-proceeding stop policy.
#![cfg(test)]
use crate::file_run::{factory as file_run, interface::FileRunServicePort as _};
use crate::operator_catalog::concepts::operator_bindings;
use crate::operator_catalog::types::ProjectArguments;
use crate::prepare::types::PreparedNode;
use crate::run::interface::RunServicePort;
use crate::run::types::{ColoringFingerprint, FrameColoring, FrameSlot, SlotColoring};
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;
use crate::stops::types::StopAnswer;
use crate::test_dispatch::Proceed;
use crate::test_tables::{PORTS, PortCall, Store, TestTable};
use crate::test_worker::Inputs;
use crate::test_worker::Work;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::worker_write::interface::WorkerWriteServicePort as _;
use crate::{
    operands::types::AsOfBound, operands::types::OutputColumn, operands::types::Side,
    operator_catalog::errors::OperatorFault,
    operator_catalog::interface::OperatorCatalogServicePort as _,
    operator_catalog::types::AntijoinArguments, operator_catalog::types::AsOfArguments,
    operator_catalog::types::OperatorCall, operator_catalog::types::OperatorName,
    operator_catalog::types::UnionArguments, prepare::types::Gate, prepare::types::PlanInput,
    run::types::FileBuffers, run::types::NodeTable, test_operations, test_worker,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::tables::types::WorkerShare;
use ryo_tree::tree_read::interface::TreeReadServicePort;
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
    let catalog = crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let mut checked = HashSet::new();
    for call in test_operations::calls() {
        let name = catalog.name(&call);
        assert!(checked.insert(name));
        for count in [0, 3] {
            let mut normal = test_operations::workload(name, count, Off)?;
            let mut other = test_operations::workload(name, count, Off)?;
            let expected = published(test_worker::execute(&mut normal)?)?;
            let kernels = test_worker::kernels(crate::kernel_fixture::symbols(Off), Off);
            let stops = Proceed(
                crate::builder::prefix(Off, &other.input.tree),
                kernels.selected_functions().clone(),
            );
            let mut driver = crate::run::factory::new(
                crate::run_driver::factory::new(
                    kernels,
                    stops,
                    crate::builder::evaluator(Off),
                    crate::fact_selection::factory::new(Off, crate::write_policy::factory::new),
                    Off,
                ),
                crate::frame_owner::factory::new(
                    Store::<false>::default(),
                    Off,
                    crate::write_policy::factory::new,
                ),
            );
            // The bound lookup and policy survive a file boundary. Row buffers must reset.
            for pass in 0_u8..2 {
                file_run::new(&mut driver, &mut other.input, &mut other.context)
                    .run(&other.plan, other.node)?;
                let alternate = published(driver.table(other.node))?;
                assert_eq!(
                    alternate, expected,
                    "{name:?} receiving {count} rows on pass {pass}"
                );
                driver.ended();
            }
        }
    }
    assert_eq!(checked.len(), 34);
    Ok(())
}

/// Each required input is empty in turn while every other physical input remains populated.
#[test]
fn each_required_input_can_empty_the_operator() -> Result<(), OperatorFault> {
    let catalog = crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let mut seen = HashSet::new();
    for call in test_operations::calls() {
        let name = catalog.name(&call);
        let registered = test_operations::workload(name, 3, Off)?;
        let empties: Vec<Vec<_>> = match &PreparedNode::from((&registered.plan, registered.node))
            .summary
            .gate
        {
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
            let kernels = test_worker::kernels(crate::kernel_fixture::symbols(Off), Off);
            let stops = Proceed(
                crate::builder::prefix(Off, &work.input.tree),
                kernels.selected_functions().clone(),
            );
            let mut driver = crate::run::factory::new(
                crate::run_driver::factory::new(
                    kernels,
                    stops,
                    crate::builder::evaluator(Off),
                    crate::fact_selection::factory::new(Off, crate::write_policy::factory::new),
                    Off,
                ),
                crate::frame_owner::factory::new(
                    Store::<false>::default(),
                    Off,
                    crate::write_policy::factory::new,
                ),
            );
            file_run::new(&mut driver, &mut work.input, &mut work.context)
                .run(&work.plan, work.node)?;
            assert_eq!(
                published(driver.table(work.node))?,
                Vec::<Vec<u64>>::new(),
                "{name:?} input {inputs:?}"
            );
        }
    }
    assert_eq!(seen.len(), 33);
    Ok(())
}

#[derive(Default)]
struct ThreadRecordingFactory(Mutex<Vec<ThreadId>>);
impl TablesServicePort for ThreadRecordingFactory {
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

/// The creating thread owns the only store, and dropping its buffers releases the last table handle.
#[test]
fn file_buffers_keep_their_tables_on_the_worker() {
    let factory = ThreadRecordingFactory::default();
    let caller = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let mut work = test_operations::workload(OperatorName::Project, 3, Off).unwrap();
                *work.worker.frame_mut() =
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
        crate::kernel_fixture::symbols(Off),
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
    let scoped = {
        let buffers = &mut work.worker.restricted_frame();
        file_run::new(buffers, &mut work.input, &mut work.context).as_of_excluding(
            &work.plan,
            0.into(),
            &[4.into()],
        )?;
        assert_eq!(published(buffers.table(0.into()))?, [[9, 91]]);
        file_run::new(buffers, &mut work.input, &mut work.context).run(&work.plan, work.node)?;
        published(buffers.table(work.node))?
    };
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
            let mut buffers = crate::test_dispatch::traced(&work.worker, Off);
            let mut inputs = Inputs::<_, true>::from(work.input);
            for first in [true, false] {
                let _previous = PORTS.replace(Some(Vec::new()));
                let result = file_run::new(&mut buffers, &mut inputs, &mut work.context)
                    .run(&work.plan, work.node);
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
    work.worker.writes().release(output.clone());
    assert_eq!(
        published(work.worker.table(work.node)).unwrap(),
        [[0, 0], [0, 1], [1, 2]]
    );
    work.worker.ended();
    assert!(matches!(
        work.worker.rows(0.into()),
        crate::run::types::NodeRows::Absent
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
        {
            let buffers = &mut work.worker.restricted_frame();
            file_run::new(buffers, &mut work.input, &mut work.context)
                .run(&work.plan, work.node)
                .unwrap();
            let NodeTable::Materialized(owned) = buffers.table(work.node) else {
                panic!("expected temporary projected rows");
            };
            assert!(!Arc::ptr_eq(loan.as_ref(), owned.as_ref()));
            temporary = Some(Arc::as_ptr(owned.as_ref()).addr());
            panic!("restricted consumer failed");
        };
    }))
    .unwrap_err();
    assert_eq!(
        failure.downcast_ref::<&str>(),
        Some(&"restricted consumer failed")
    );
    let NodeTable::Materialized(restored) = work.worker.table(work.node) else {
        panic!("expected the prior frame after unwinding");
    };
    assert!(Arc::ptr_eq(loan.as_ref(), restored.as_ref()));
    assert_eq!(restored.rows_as_words(), [[0, 0], [0, 1], [1, 2]]);
    let recycled = temporary.unwrap();
    assert!(
        work.worker
            .as_ref()
            .pooled_addresses()
            .any(|addr| addr == recycled)
    );
    let next = {
        let buffers = &mut work.worker.restricted_frame();
        file_run::new(buffers, &mut work.input, &mut work.context).run(&work.plan, work.node)?;
        buffers.table(work.node)
    };
    let NodeTable::Materialized(next) = next else {
        panic!("expected a second temporary");
    };
    assert_eq!(Arc::as_ptr(next.as_ref()).addr(), recycled);
    assert_eq!(next.rows_as_words(), loan.rows_as_words());
    Ok(())
}

/// Moving a slot inside a restricted evaluation cannot change the meaning of
/// the restored outer rows, even if the inner operation returns normally.
#[test]
fn restricted_recoloring_restores_the_original_projection() -> Result<(), OperatorFault> {
    let mut work = test_operations::workload(OperatorName::Project, 3, Off)?;
    let NodeTable::Materialized(original) = test_worker::execute(&mut work)? else {
        panic!("projection missing");
    };
    let node = work.node;
    {
        let temporary = &mut work.worker.restricted_frame();
        temporary.set_coloring(FrameColoring::Colored(Arc::new(SlotColoring {
            fingerprint: ColoringFingerprint(17),
            node_to_slot: Box::from([FrameSlot(1)]),
            slot_count: 2_usize.into(),
        })));
        assert!(matches!(temporary.table(node), NodeTable::Absent));
    };
    let NodeTable::Materialized(restored) = work.worker.table(node) else {
        panic!("temporary coloring hid the original projection");
    };
    assert!(Arc::ptr_eq(original.as_ref(), restored.as_ref()));
    Ok(())
}

/// A nested operation can protect its own output. This must not remap the
/// caller's slot on panic or release it when that temporary goes away.
#[test]
fn restricted_protection_restores_the_original_projection() -> Result<(), OperatorFault> {
    let mut work = test_operations::workload(OperatorName::Project, 3, Off)?;
    work.worker
        .set_coloring(FrameColoring::Colored(Arc::new(SlotColoring {
            fingerprint: ColoringFingerprint(18),
            node_to_slot: Box::from([FrameSlot(0)]),
            slot_count: 1_usize.into(),
        })));
    let NodeTable::Materialized(original) = test_worker::execute(&mut work)? else {
        panic!("projection missing");
    };
    let node = work.node;
    let failure = std::panic::catch_unwind(AssertUnwindSafe(|| {
        {
            let temporary = &mut work.worker.restricted_frame();
            temporary.protect(&[node]);
            panic!("abort protected restriction");
        };
    }))
    .unwrap_err();
    assert_eq!(
        failure.downcast_ref::<&str>(),
        Some(&"abort protected restriction")
    );
    let NodeTable::Materialized(restored) = work.worker.table(node) else {
        panic!("temporary protection hid the original projection");
    };
    assert!(Arc::ptr_eq(original.as_ref(), restored.as_ref()));
    work.worker.release_frame_nodes(&[node]);
    assert!(matches!(work.worker.table(node), NodeTable::Absent));
    Ok(())
}

/// Use two projection steps so the stop decision has an indirect dependency
/// on the request seed, beyond the immediate stored-row check.
fn seeded_projection() -> (
    Shape,
    Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>,
) {
    let schema = Shape::from(vec![ShapeColumn {
        name: "name".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let base = OperatorCall::Base(0.into());
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["name".to_owned().into()],
    });
    let mut work = test_worker::restore_graph(
        crate::builder::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (&base, &[PlanInput::Relation(0.into())]),
            (&project, &[PlanInput::Node(0.into())]),
            (&project, &[PlanInput::Node(1.into())]),
        ],
        std::slice::from_ref(&schema),
        vec![TestTable::from_rows(&schema, &[&[91]])],
        Off,
    )
    .unwrap();
    work.worker
        .seed(0.into(), TestTable::from_rows(&schema, &[]));
    assert_eq!(stop(&mut work), StopAnswer::Empty);
    (schema, work)
}

fn stop(
    work: &mut Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>,
) -> StopAnswer {
    file_run::new(&mut work.worker, &mut work.input, &mut work.context)
        .stopped(&work.plan, work.node)
}

/// A request-wide seed survives restriction. The caller's cached indirect
/// stop must describe the new seed, even when a second restriction wrote it.
#[test]
fn a_seed_changed_in_a_nested_restriction_invalidates_outer_stops() {
    let (schema, mut work) = seeded_projection();
    {
        let inner = &mut work.worker.restricted_frame();
        {
            let nested = &mut inner.restricted_frame();
            nested.seed(0.into(), TestTable::from_rows(&schema, &[&[48]]));
        };
    };
    let NodeTable::Materialized(seed) = work.worker.table(0.into()) else {
        panic!("request seed must persist");
    };
    assert_eq!(seed.rows_as_words(), [[48]]);
    assert_eq!(stop(&mut work), StopAnswer::Proceed);
    let NodeTable::Materialized(table) = test_worker::execute(&mut work).unwrap() else {
        panic!("expected the new seed to reach the projection");
    };
    assert_eq!(table.rows_as_words(), [[48]]);
}

#[test]
fn ending_the_request_invalidates_stops_derived_from_its_seed() {
    let (_, mut work) = seeded_projection();
    work.worker.request_ended();
    assert!(matches!(work.worker.table(0.into()), NodeTable::Absent));
    assert_eq!(stop(&mut work), StopAnswer::Proceed);
    assert_eq!(
        published(test_worker::execute(&mut work).unwrap()).unwrap(),
        [[91]]
    );
}

/// A parent can already have private changes when a nested restriction resets
/// request state. Independent frame protection must unwind one level at a time.
#[test]
fn nested_reset_preserves_each_callers_protections_and_releases_the_shared_seed() {
    let (_, mut work) = seeded_projection();
    let root = 0.into();
    let outer = 1.into();
    let inner = 2.into();
    work.worker.protect(&[root]);
    {
        let first = &mut work.worker.restricted_frame();
        first.protect(&[root, outer]);
        {
            let second = &mut first.restricted_frame();
            assert!(second.frame().scratch.protected.contains(&root));
            assert!(second.frame().scratch.protected.contains(&outer));
            second.request_ended();
            assert!(second.frame().scratch.protected.is_empty());
            second.protect(&[inner]);
        };
        assert!(first.frame().scratch.protected.contains(&root));
        assert!(first.frame().scratch.protected.contains(&outer));
        assert!(!first.frame().scratch.protected.contains(&inner));
        assert!(matches!(first.table(root), NodeTable::Absent));
    };
    assert!(work.worker.frame().scratch.protected.contains(&root));
    assert!(!work.worker.frame().scratch.protected.contains(&outer));
    assert!(!work.worker.frame().scratch.protected.contains(&inner));
    assert!(matches!(work.worker.table(root), NodeTable::Absent));
    assert_eq!(stop(&mut work), StopAnswer::Proceed);
}

/// Read-only restriction must not turn a known stop into a fresh recursive lookup.
#[test]
fn an_unchanged_restriction_preserves_the_live_stop_and_its_storage() {
    let (_, mut work) = seeded_projection();
    let before = &work.worker.frame().scratch;
    let epoch = before.known_epoch;
    let address = before.known.as_ptr();
    let cached = before.known[2];
    assert_eq!(cached.epoch, epoch);
    assert_eq!(cached.answer, StopAnswer::Empty);
    {
        let inner = &mut work.worker.restricted_frame();
        assert!(inner.frame().scratch.known.is_empty());
        assert!(matches!(inner.table(0.into()), NodeTable::Materialized(_)));
        {
            let nested = &mut inner.restricted_frame();
            assert!(matches!(nested.table(0.into()), NodeTable::Materialized(_)));
        };
    };
    let after = &work.worker.frame().scratch;
    assert_eq!(after.known_epoch, epoch);
    assert_eq!(after.known.as_ptr(), address);
    assert_eq!(after.known[2].epoch, epoch);
    assert_eq!(after.known[2].answer, StopAnswer::Empty);
}

#[test]
fn an_unwinding_restriction_keeps_the_new_seed_and_invalidates_the_old_stop() {
    let (schema, mut work) = seeded_projection();
    let epoch = work.worker.frame().scratch.known_epoch;
    let failure = std::panic::catch_unwind(AssertUnwindSafe(|| {
        {
            let inner = &mut work.worker.restricted_frame();
            {
                let nested = &mut inner.restricted_frame();
                nested.seed(0.into(), TestTable::from_rows(&schema, &[&[73]]));
                panic!("abort after seed");
            };
        };
    }))
    .unwrap_err();
    assert_eq!(failure.downcast_ref::<&str>(), Some(&"abort after seed"));
    assert_ne!(work.worker.frame().scratch.known_epoch, epoch);
    assert_eq!(stop(&mut work), StopAnswer::Proceed);
    assert_eq!(
        published(test_worker::execute(&mut work).unwrap()).unwrap(),
        [[73]]
    );
}
