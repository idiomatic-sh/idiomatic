//! Repeated readers use the same completed capture and preserve each file's split order.
#![cfg(test)]
use crate::run::interface::RunServicePort as _;
use crate::run::service as run;
use crate::run::service::rows;
use crate::test_streams::{node, relation};
use crate::test_tables::{PORTS, PortCall, Store, TestTable};
use crate::test_worker::Inputs;
use crate::{
    AntijoinArguments, FileBuffers, NodeRows, NodeTable, OperatorCall, OperatorFault, PlanInput,
    UnionArguments, test_streams, test_worker,
};
use instrumentation::Off;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use std::sync::Arc;

const SOURCE: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/streaming/held/test.rs";
#[test]
fn succeeds() {
    let names = ["abc", "ab", "xab", "abab"];
    let mut work = test_streams::file(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[
            (test_streams::capture(), vec![relation()]),
            (test_streams::equals("a", "a"), vec![node(0)]),
            (test_streams::equals("a", "ab"), vec![node(0)]),
        ],
        &["abc", "ab", "xab", "abab", "a"],
        names.map(|name| (name, 0)),
        Off,
    )
    .unwrap();
    let spellings = |worker: &mut _, rows: Vec<Vec<u64>>| {
        rows.into_iter()
            .map(|row| {
                (
                    row[0],
                    test_streams::text(worker, row[7]),
                    test_streams::text(worker, row[8]),
                )
            })
            .collect::<Vec<_>>()
    };
    let first = test_streams::output(&mut work, 1).unwrap();
    let second = test_streams::output(&mut work, 2).unwrap();
    assert_eq!(
        spellings(&mut work, first),
        [
            (0, b"a".to_vec(), b"bc".to_vec()),
            (1, b"a".to_vec(), b"b".to_vec()),
            (3, b"a".to_vec(), b"bab".to_vec())
        ]
    );
    crate::cases::check(
        SOURCE,
        "a_node_with_two_readers_is_held",
        &[
            (0, b"ab".to_vec(), b"c".to_vec()),
            (3, b"ab".to_vec(), b"ab".to_vec()),
        ]
        .as_slice(),
        &spellings(&mut work, second).as_slice(),
    );
    let mut emitted = test_streams::file(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[
            (test_streams::capture(), vec![relation()]),
            (test_streams::equals("a", "a"), vec![node(0)]),
        ],
        &["abc", "ab", "xab", "abab", "a"],
        names.map(|name| (name, 0)),
        Off,
    )
    .unwrap();
    assert_eq!(test_streams::output(&mut emitted, 1).unwrap().len(), 3);
    let before = u64::from(run::counts(&emitted.worker).step_runs);
    let all = test_streams::output(&mut emitted, 0).unwrap();
    assert_eq!(
        all.iter().map(|row| row[0]).collect::<Vec<_>>(),
        [0, 0, 1, 2, 2, 3, 3, 3]
    );
    crate::cases::check(
        SOURCE,
        "an_emitted_middle_node_is_held",
        &before,
        &u64::from(run::counts(&emitted.worker).step_runs),
    );
    run::ended(&mut work.worker);
    assert!(matches!(rows(&work.worker, 0.into()), NodeRows::Absent));
}

/// A restricted Select, Union or Antijoin produces a private right table. The
/// consumer releases that table and all gathered inputs after borrowing them.
#[test]
fn restricted_right_tables_are_recycled_on_success_and_refusal() -> Result<(), OperatorFault> {
    let names = || vec!["key".to_owned().into(), "payload".to_owned().into()];
    let anti = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: names(),
        right_on: names(),
    });
    let union = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let select = test_streams::all_selected();
    let first = [PlanInput::Relation(1.into())];
    let pair = [first[0], PlanInput::Relation(2.into())];
    for (right, sources, malformed) in [
        (&select, first.as_slice(), false),
        (&union, pair.as_slice(), false),
        (&anti, pair.as_slice(), false),
        (&anti, pair.as_slice(), true),
    ] {
        let mut work =
            super::super::probes::test::anti_fixture(right, sources, &[&[4, 20], &[4, 21]]);
        if malformed {
            work.input.tables[2] =
                TestTable::from_rows(&crate::test_dispatch::numeric_shape(1), &[&[4]]);
        }
        let lent = work
            .input
            .tables
            .iter()
            .map(|table| Arc::as_ptr(table.as_ref()).addr())
            .collect::<Vec<_>>();
        let mut inputs = Inputs::<_, true>::from(work.input);
        let mut worker = FileBuffers::from(Store::<true>::default());
        for warm in [false, true] {
            let _prior = PORTS.replace(Some(vec![]));
            let result = work.driver.run(
                &work.plan,
                work.node,
                &mut worker,
                &mut inputs,
                &mut work.context,
            );
            let calls = PORTS.take().expect("started store trace");
            let public = if malformed {
                assert_eq!(result, Err(OperatorFault::ShapeMismatch));
                None
            } else {
                result?;
                let NodeTable::Materialized(out) = crate::run::service::table(&worker, work.node)
                else {
                    panic!("missing anti result");
                };
                assert_eq!(out.rows_as_words(), [[4, 21]]);
                Some(Arc::as_ptr(out.as_ref()).addr())
            };
            assert_private_tables_recycled(&calls, &lent, public, &worker.store);
            if warm {
                assert!(
                    !calls.contains(&PortCall::Prepare),
                    "reprepared identical physical inputs: {calls:?}"
                );
            }
            run::ended(&mut worker);
        }
    }
    Ok(())
}

/// Every private reader must be finished before the store accepts its backing allocation.
fn assert_private_tables_recycled(
    calls: &[PortCall],
    lent: &[usize],
    public: Option<usize>,
    store: &Store<true>,
) {
    assert!(
        calls
            .iter()
            .any(|call| matches!(call, PortCall::Release(_))),
        "{calls:?}"
    );
    assert!(
        !calls.iter().any(|call| matches!(call, PortCall::Cell(_))),
        "row emission crossed the table's cell port: {calls:?}"
    );
    for (after, call) in calls.iter().enumerate() {
        if let PortCall::Read(id) = call
            && !lent.contains(id)
            && Some(*id) != public
        {
            assert!(
                calls[after + 1..].contains(&PortCall::Release(*id))
                    && store.pooled_addresses().any(|address| address == *id),
                "private projection {id} was read but never returned: {calls:?}"
            );
        }
        if let PortCall::Release(id) = call {
            assert!(!lent.contains(id), "released provider table: {calls:?}");
        }
    }
    assert!(store.pooled_tables() > 0);
}

/// The inner antijoin requests only the active keys from a union. Its second
/// input names payload before key, so a surviving row must be gathered in reverse.
#[test]
fn nested_restricted_union_aligns_columns_and_returns_both_private_results()
-> Result<(), OperatorFault> {
    let shape = |fields: [&str; 2]| {
        Shape::from(
            fields
                .map(|name| ShapeColumn {
                    name: name.to_owned().into(),
                    kind: CellKind::Number,
                })
                .to_vec(),
        )
    };
    let normal = shape(["key", "payload"]);
    let reversed = shape(["payload", "key"]);
    let names = || vec!["key".to_owned().into(), "payload".to_owned().into()];
    let anti = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: names(),
        right_on: names(),
    });
    let union = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let tables = vec![
        TestTable::from_rows(&normal, &[&[4, 20], &[4, 21], &[4, 22]]),
        TestTable::from_rows(&normal, &[&[4, 20], &[4, 21], &[8, 80]]),
        TestTable::from_rows(&normal, &[&[8, 80], &[5, 50]]),
        TestTable::from_rows(&reversed, &[&[21, 4], &[80, 8]]),
    ];
    let lent = tables
        .iter()
        .map(|table| Arc::as_ptr(table.as_ref()).addr())
        .collect::<Vec<_>>();
    let mut work = test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[
            (
                &union,
                &[PlanInput::Relation(2.into()), PlanInput::Relation(3.into())],
            ),
            (
                &anti,
                &[PlanInput::Relation(1.into()), PlanInput::Node(0.into())],
            ),
            (
                &anti,
                &[PlanInput::Relation(0.into()), PlanInput::Node(1.into())],
            ),
        ],
        &[normal.clone(), normal.clone(), normal, reversed],
        tables,
        Off,
    )?;
    let mut inputs = Inputs::<_, true>::from(work.input);
    let mut worker = FileBuffers::from(Store::<true>::default());
    let _prior = PORTS.replace(Some(vec![]));
    let run = work.driver.run(
        &work.plan,
        work.node,
        &mut worker,
        &mut inputs,
        &mut work.context,
    );
    let calls = PORTS.take().expect("nested physical trace");
    run?;
    let NodeTable::Materialized(out) = crate::run::service::table(&worker, work.node) else {
        panic!("missing nested result")
    };
    assert_eq!(out.rows_as_words(), [[4, 21], [4, 22]]);
    for inner in [0.into(), 1.into()] {
        assert!(matches!(
            crate::run::service::table(&worker, inner),
            NodeTable::Absent
        ));
    }
    assert_private_tables_recycled(
        &calls,
        &lent,
        Some(Arc::as_ptr(out.as_ref()).addr()),
        &worker.store,
    );
    Ok(())
}
