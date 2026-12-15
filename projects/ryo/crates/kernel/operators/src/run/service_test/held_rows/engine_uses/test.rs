//! Two engine borrows or a dependent projection may read the same completed producer.
#![cfg(test)]
use crate::run::service as run;
use crate::run::service::rows;
use crate::test_streams::{all_selected, node, output, relation};
use crate::{NodeRows, NodeTable, test_streams};
use instrumentation::Off;

const SOURCE: &str = "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/held_rows/engine_uses/test.rs";
#[test]
fn succeeds() {
    #[derive(Clone, Copy)]
    enum Action {
        Run(u32),
        Borrow,
    }
    let producer = [vec![0, 0, 0, 0, 0, 0, 0], vec![1, 0, 0, 0, 1, 0, 0]];
    for (label, sequence) in [
        (
            "an_engine_use_before_a_later_node_reader_keeps_the_rows",
            &[Action::Run(0), Action::Borrow, Action::Run(1)][..],
        ),
        (
            "a_node_reader_before_the_engine_use_leaves_the_rows_to_it",
            &[Action::Run(1), Action::Borrow][..],
        ),
        (
            "a_node_two_rules_emit_waits_for_both_uses",
            &[Action::Run(0), Action::Borrow, Action::Borrow][..],
        ),
    ] {
        let mut calls = vec![(all_selected(), vec![relation()])];
        let has_reader = sequence
            .iter()
            .any(|action| matches!(action, Action::Run(1)));
        if has_reader {
            calls.push((test_streams::project(&["node"]), vec![node(0)]));
        }
        let mut worker = test_streams::file(
            crate::builder::empty_tree(),
            ryo_symbols::factory::new(Off),
            &calls,
            &["a"],
            [("a", 0), ("a", 0)],
            Off,
        )
        .unwrap();
        let mut readers = Vec::new();
        for &action in sequence {
            match action {
                Action::Run(0) => assert_eq!(output(&mut worker, 0).unwrap(), producer),
                Action::Run(id) => assert_eq!(output(&mut worker, id).unwrap(), [vec![0], vec![1]]),
                Action::Borrow => {
                    let NodeTable::Materialized(value) = run::table(&worker.worker, 0.into())
                    else {
                        panic!("producer was released before the engine read it")
                    };
                    assert_eq!(value.rows_as_words(), producer);
                    readers.push(value);
                }
            }
            assert!(matches!(
                rows(&worker.worker, 0.into()),
                NodeRows::Materialized(_)
            ));
        }
        let executions = u64::from(run::counts(&worker.worker).step_runs);
        run::ended(&mut worker.worker);
        assert!(matches!(rows(&worker.worker, 0.into()), NodeRows::Absent));
        for handle in readers {
            assert_eq!(handle.rows_as_words(), producer);
        }
        crate::cases::check(SOURCE, label, &(1 + u64::from(has_reader)), &executions);
    }
}
