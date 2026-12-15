//! Repeated readers use the same completed capture and preserve each file's split order.
#![cfg(test)]
use crate::NodeRows;
use crate::run::service::{counts, ended, rows};
use crate::test_streams::{capture, equals, file, node, output, relation, text};
use instrumentation::Off;
const SOURCE: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/streaming/held/test.rs";
#[test]
fn succeeds() {
    let names = ["abc", "ab", "xab", "abab"];
    let mut work = file(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[
            (capture(), vec![relation()]),
            (equals("a", "a"), vec![node(0)]),
            (equals("a", "ab"), vec![node(0)]),
        ],
        &["abc", "ab", "xab", "abab", "a"],
        names.map(|name| (name, 0)),
        Off,
    )
    .unwrap();
    let spellings = |worker: &mut _, rows: Vec<Vec<u64>>| {
        rows.into_iter()
            .map(|row| (row[0], text(worker, row[7]), text(worker, row[8])))
            .collect::<Vec<_>>()
    };
    let first = output(&mut work, 1).unwrap();
    let second = output(&mut work, 2).unwrap();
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
    let mut emitted = file(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[
            (capture(), vec![relation()]),
            (equals("a", "a"), vec![node(0)]),
        ],
        &["abc", "ab", "xab", "abab", "a"],
        names.map(|name| (name, 0)),
        Off,
    )
    .unwrap();
    assert_eq!(output(&mut emitted, 1).unwrap().len(), 3);
    let before = u64::from(counts(&emitted.worker).step_runs);
    let all = output(&mut emitted, 0).unwrap();
    assert_eq!(
        all.iter().map(|row| row[0]).collect::<Vec<_>>(),
        [0, 0, 1, 2, 2, 3, 3, 3]
    );
    crate::cases::check(
        SOURCE,
        "an_emitted_middle_node_is_held",
        &before,
        &u64::from(counts(&emitted.worker).step_runs),
    );
    ended(&mut work.worker);
    assert!(matches!(rows(&work.worker, 0.into()), NodeRows::Absent));
}

/// A restricted Select, Union or Antijoin produces a private right table. The
/// consumer releases that table and all gathered inputs after borrowing them.
#[test]
fn restricted_right_tables_are_recycled_on_success_and_refusal() -> Result<(), crate::OperatorFault>
{
    use crate::test_tables::{PORTS, PortCall, Store, TestTable};
    use crate::{OperatorCall, PlanInput, Run as _, test_worker};
    let names = || vec!["key".to_owned().into(), "payload".to_owned().into()];
    let anti = OperatorCall::Antijoin(crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: names(),
        right_on: names(),
    });
    let union = OperatorCall::Union(crate::UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let select = crate::test_streams::all_selected();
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
            .map(|table| std::sync::Arc::as_ptr(table.as_ref()).addr())
            .collect::<Vec<_>>();
        let mut inputs = test_worker::Inputs::<_, true>::from(work.input);
        let mut worker = crate::FileBuffers::from(Store::<true>::default());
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
                assert_eq!(result, Err(crate::OperatorFault::ShapeMismatch));
                None
            } else {
                result?;
                let crate::NodeTable::Materialized(out) =
                    crate::run::service::table(&worker, work.node)
                else {
                    panic!("missing anti result");
                };
                assert_eq!(out.rows_as_words(), [[4, 21]]);
                Some(std::sync::Arc::as_ptr(out.as_ref()).addr())
            };
            assert_private_tables_recycled(&calls, &lent, public, &worker.as_ref().store);
            if warm {
                assert!(
                    !calls.contains(&PortCall::Prepare),
                    "reprepared identical physical inputs: {calls:?}"
                );
            }
            ended(&mut worker);
        }
    }
    Ok(())
}

/// Every private reader must be finished before the store accepts its backing allocation.
fn assert_private_tables_recycled(
    calls: &[crate::test_tables::PortCall],
    lent: &[usize],
    public: Option<usize>,
    store: &crate::test_tables::Store<true>,
) {
    use crate::test_tables::PortCall;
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
-> Result<(), crate::OperatorFault> {
    use crate::test_tables::{PORTS, Store, TestTable};
    use crate::{OperatorCall, PlanInput, Run as _, test_worker};
    let shape = |fields: [&str; 2]| {
        ryo_table::table::schema::Shape::from(
            fields
                .map(|name| ryo_table::table::types::ShapeColumn {
                    name: name.to_owned().into(),
                    kind: ryo_table::table::types::CellKind::Number,
                })
                .to_vec(),
        )
    };
    let normal = shape(["key", "payload"]);
    let reversed = shape(["payload", "key"]);
    let names = || vec!["key".to_owned().into(), "payload".to_owned().into()];
    let anti = OperatorCall::Antijoin(crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: names(),
        right_on: names(),
    });
    let union = OperatorCall::Union(crate::UnionArguments {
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
        .map(|table| std::sync::Arc::as_ptr(table.as_ref()).addr())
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
    let mut inputs = test_worker::Inputs::<_, true>::from(work.input);
    let mut worker = crate::FileBuffers::from(Store::<true>::default());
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
    let crate::NodeTable::Materialized(out) = crate::run::service::table(&worker, work.node) else {
        panic!("missing nested result")
    };
    assert_eq!(out.rows_as_words(), [[4, 21], [4, 22]]);
    for inner in [0.into(), 1.into()] {
        assert!(matches!(
            crate::run::service::table(&worker, inner),
            crate::NodeTable::Absent
        ));
    }
    assert_private_tables_recycled(
        &calls,
        &lent,
        Some(std::sync::Arc::as_ptr(out.as_ref()).addr()),
        &worker.as_ref().store,
    );
    Ok(())
}
