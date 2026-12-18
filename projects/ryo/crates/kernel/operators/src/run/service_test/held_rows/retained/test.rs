//! The signed worker keeps file outputs until end; the store owns its recycled buffers.
#![cfg(test)]
use super::super::test::Host;
use crate::compare::types::Function;
use crate::compare::types::FunctionCall;
use crate::compare::types::PlanExpression;
use crate::file_run::interface::FileSessionServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::UnionArguments;
use crate::plan_inputs::interface::PlanInputsServicePort as _;
use crate::prepare::types::BoundObservationPlace;
use crate::prepare::types::FrontierPlace;
use crate::prepare::types::PlanInput;
use crate::prepare::types::PreparedNode;
use crate::run::interface::RunServicePort as _;
use crate::run::types::FactRows;
use crate::run::types::HeldRows;
use crate::run::types::NodeRows;
use crate::run::types::NodeTable;
use crate::test_streams;
use crate::test_streams::{column, literal};
use crate::test_tables::{PORTS, PortCall, TestTable};
use crate::test_worker;
use crate::test_worker::Inputs;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use std::cell::Cell;
use std::sync::Arc;

const SOURCE: &str = "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/held_rows/retained/test.rs";

fn prefix(value: &str) -> OperatorCall {
    test_streams::select(PlanExpression::Call(FunctionCall {
        function: Function::StartsWith,
        arguments: vec![column("name"), literal(value)],
    }))
}
fn probe(left: PlanInput<'static>) -> (OperatorCall, Vec<PlanInput<'static>>) {
    (
        test_streams::join("name", "name", &[("node", "l", "node")]),
        vec![left, test_streams::relation()],
    )
}
#[test]
fn file_end_releases_only_produced_outputs() {
    let mut releases = Vec::new();
    for other in [4_usize, 64] {
        let mut calls = vec![(prefix("n0"), vec![test_streams::relation()])];
        calls.extend(
            std::iter::repeat_with(|| (prefix("n1"), vec![test_streams::relation()])).take(other),
        );
        calls.extend([
            probe(test_streams::relation()),
            probe(test_streams::relation()),
        ]);
        let mut work = test_streams::file(
            crate::run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &calls,
            &["n0", "n1", "n2"],
            [("n0", 1), ("n1", 1), ("n2", 1)],
            Off,
        )
        .unwrap();
        assert_eq!(
            test_streams::output(&mut work, 0).unwrap(),
            [vec![0, 0, 0, 0, 0, 0, 1]]
        );
        let before = work.worker.as_ref().pooled_tables();
        work.worker.ended();
        let after = work.worker.as_ref().pooled_tables();

        for place in 0..u32::try_from(calls.len()).unwrap() {
            assert!(matches!(work.worker.rows(place.into()), NodeRows::Absent));
        }
        work.worker.ended();
        releases.push((after - before, work.worker.as_ref().pooled_tables() - after));
    }
    crate::cases::check(
        SOURCE,
        "a_files_end_releases_what_it_filled_whatever_the_programs_size",
        &[1, 1],
        &[releases[0].0, releases[1].0],
    );
    crate::cases::check(
        SOURCE,
        "an_empty_files_end_does_no_work_whatever_the_programs_size",
        &[0, 0],
        &[releases[0].1, releases[1].1],
    );
}

#[test]
fn real_large_then_small() {
    let hosted = PlanInput::Hosted(0.into());
    let key_probe = |left| {
        (
            test_streams::join("name", "name", &[("node", "l", "node")]),
            vec![left, hosted],
        )
    };
    let calls = [
        (prefix("n"), vec![hosted]),
        (test_streams::project(&["name"]), vec![hosted]),
        (test_streams::project(&["name"]), vec![hosted]),
        (
            OperatorCall::Union(UnionArguments {
                left: 0.into(),
                right: 1.into(),
                extra: Vec::new(),
            }),
            vec![test_streams::node(1), test_streams::node(2)],
        ),
        key_probe(hosted),
        key_probe(test_streams::node(0)),
    ];
    let names = (0..10_000_usize)
        .map(|index| format!("n{index}"))
        .collect::<Vec<_>>();
    let names = names.iter().map(String::as_str).collect::<Vec<_>>();
    let mut big = test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &calls,
        &names,
        names.iter().copied().map(|word| (word, 1)),
        Off,
    )
    .unwrap();
    let FactRows::Lent(big_rows) = big.input.facts(0.into()) else {
        panic!("missing source")
    };
    let source_shape = PreparedNode::from((&big.plan, 0.into())).shape;
    let words = big_rows.rows_as_words();
    let small_rows = TestTable::from_rows(
        source_shape,
        &words[..3].iter().map(Vec::as_slice).collect::<Vec<_>>(),
    );
    let mut kept = [Vec::new(), Vec::new(), Vec::new()];
    for (size, source) in [(10_000_usize, big_rows), (3, small_rows)] {
        big.input.hosted = vec![source];
        let ids = (0..u64::try_from(size).unwrap())
            .map(|id| vec![id])
            .collect::<Vec<_>>();
        let at_open = big.worker.as_ref().pooled_tables();
        for (record, ordinal) in kept.iter_mut().zip([3, 4, 5]) {
            let before = u64::from(big.worker.counts().step_runs);
            let answers = test_streams::output(&mut big, ordinal).unwrap();
            assert_eq!(answers, ids);
            record.push((
                answers.len(),
                u64::from(big.worker.counts().step_runs) - before,
            ));
        }

        let before_end = big.worker.as_ref().pooled_tables();
        if size == 3 {
            assert!(
                before_end < at_open,
                "small file must borrow previously recycled tables"
            );
        }
        big.worker.ended();
        assert!(
            big.worker.as_ref().pooled_tables() > before_end,
            "file end must recycle the results it held"
        );
        for place in 0..6 {
            assert!(matches!(big.worker.rows(place.into()), NodeRows::Absent));
        }
        assert_eq!(u64::from(big.worker.counts().step_runs), 0);
    }
    for ((label, step_count), observed) in [
        ("a_big_files_repeats_room_is_not_kept_past_the_cap", 3_u64),
        (
            "a_big_files_shared_index_gives_its_room_back_in_the_file",
            1,
        ),
        (
            "a_big_files_filter_decisions_room_is_not_kept_past_the_cap",
            2,
        ),
    ]
    .into_iter()
    .zip(kept)
    {
        crate::cases::check(
            SOURCE,
            label,
            &vec![(10_000, step_count), (3, step_count)],
            &observed,
        );
    }
}

#[test]
fn prepared_outputs_reuse_worker_storage() {
    for (label, stage) in [
        (
            "a_prepared_stage_reuses_pooled_room",
            (
                test_streams::project(&["name"]),
                vec![test_streams::node(0)],
            ),
        ),
        (
            "a_prepared_probe_of_its_own_index_reuses_pooled_room",
            probe(test_streams::node(0)),
        ),
    ] {
        let calls = [(prefix("n"), vec![test_streams::relation()]), stage];
        let mut w = test_streams::file(
            crate::run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &calls,
            &["n0", "n1", "n2"],
            [("n0", 1), ("n1", 1), ("n2", 1)],
            Off,
        )
        .unwrap();
        assert_eq!(
            test_streams::output(&mut w, 1).unwrap(),
            [vec![0], vec![1], vec![2]]
        );
        w.worker.ended();
        let pooled = w.worker.as_ref().pooled_tables();
        assert!(pooled > 0);
        assert_eq!(
            test_streams::output(&mut w, 1).unwrap(),
            [vec![0], vec![1], vec![2]]
        );
        // Both files run the same graph. The store has lent a recycled buffer to a live result.
        assert!(w.worker.as_ref().pooled_tables() < pooled);
        w.worker.ended();
        crate::cases::check(SOURCE, label, &pooled, &w.worker.as_ref().pooled_tables());
    }
}

/// Providers retain the backing storage even if a Base result contains zero rows.
#[test]
fn base_never_returns_provider_tables_to_the_worker_pool() -> Result<(), OperatorFault> {
    let shape = crate::test_dispatch::numeric_shape(1);
    let observation = PlanInput::Observation(BoundObservationPlace {
        rule: 0.into(),
        input: 0.into(),
    });
    for source in [
        PlanInput::Hosted(0.into()),
        observation,
        PlanInput::Frontier(FrontierPlace {
            rule: 0.into(),
            input: 0.into(),
        }),
        PlanInput::Supplied(0.into()),
        PlanInput::Relation(0.into()),
    ] {
        for values in [Vec::new(), vec![&[5_u64][..]]] {
            let provider_table = TestTable::from_rows(&shape, &values);
            let address = Arc::as_ptr(provider_table.as_ref()).addr();
            let mut work = test_worker::restore(
                crate::run_factory::empty_tree(),
                crate::kernel_fixture::symbols(Off),
                &OperatorCall::Base(0.into()),
                [source],
                std::slice::from_ref(&shape),
                vec![provider_table.clone()],
                Off,
            )?;
            work.input.hosted.push(provider_table.clone());
            let mut inputs = Inputs::<_, true>::from(work.input);
            let mut host = Host {
                original: &mut inputs,
                calls: Cell::new(0),
                frontier: HeldRows::Held(provider_table.clone()),
            };
            let mut worker = crate::test_dispatch::traced(&work.worker, Off);
            let _old = PORTS.replace(Some(vec![]));
            worker.file()(&mut host, &mut work.context).run(&work.plan, work.node)?;
            match worker.table(work.node) {
                NodeTable::Materialized(value) => {
                    assert_eq!(values, [&[5_u64][..]]);
                    assert!(Arc::ptr_eq(provider_table.as_ref(), value.as_ref()));
                }
                NodeTable::Empty => assert_eq!(values.len(), 0),
                NodeTable::Absent => panic!("requested Base was absent"),
            }
            worker.ended();
            worker.request_ended();
            let trace = PORTS.take().expect("started table trace");
            assert!(trace.contains(&PortCall::Read(address)));
            assert!(
                !trace.contains(&PortCall::Release(address)),
                "{source:?} {trace:?}"
            );
            assert_eq!(provider_table.rows_as_words(), values);
        }
    }
    Ok(())
}

/// A Base forwarding its empty producer owns the synthesized zero-row table only.
#[test]
fn base_recycles_a_synthesized_empty_input_once() -> Result<(), OperatorFault> {
    let shape = crate::test_dispatch::numeric_shape(1);
    let original = TestTable::from_rows(&shape, &[]);
    let address = Arc::as_ptr(original.as_ref()).addr();
    let base = OperatorCall::Base(0.into());
    let mut work = test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (&base, &[PlanInput::Hosted(0.into())]),
            (&base, &[test_streams::node(0)]),
        ],
        &[shape],
        Vec::new(),
        Off,
    )?;
    work.input.hosted.push(original);
    let mut inputs = Inputs::<_, true>::from(work.input);
    let mut worker = crate::test_dispatch::traced(&work.worker, Off);
    let _old = PORTS.replace(Some(vec![]));
    worker.file()(&mut inputs, &mut work.context).run(&work.plan, work.node)?;
    assert!(matches!(worker.table(work.node), NodeTable::Empty));
    worker.ended();
    worker.request_ended();
    let trace = PORTS.take().expect("started table trace");
    let released = trace
        .iter()
        .filter_map(|call| {
            if let PortCall::Release(value) = call {
                Some(*value)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(released.len(), 1, "{trace:?}");
    assert_ne!(released[0], address);
    assert!(trace.contains(&PortCall::Read(released[0])));
    assert_eq!(worker.as_ref().pooled_tables(), 1);
    Ok(())
}
