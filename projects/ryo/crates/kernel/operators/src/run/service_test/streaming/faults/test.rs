//! The historical competing spans and patterns run over their original row cardinalities.
#![cfg(test)]
use crate::test_streams::{column, node, number, relation};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    compare::types::Function, compare::types::FunctionCall, compare::types::PlanExpression,
    operator_catalog::errors::OperatorFault, run::types::NodeRows, test_streams,
};
use instrumentation::Off;

const SOURCE: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/streaming/faults/test.rs";
#[test]
fn competing_span_and_pattern() {
    for (case, bad_span, bad_pattern) in [
        (
            "a_filter_fault_on_an_earlier_row_wins_over_the_maps_in_the_next_chunk",
            2_100,
            1_500,
        ),
        (
            "a_map_fault_on_an_earlier_row_wins_over_the_filters_in_the_next_chunk",
            1_500,
            2_100,
        ),
        (
            "a_filter_fault_past_a_chunk_boundary_wins_over_the_maps_after_it",
            2_100,
            2_060,
        ),
    ] {
        let mut work = test_streams::faulting(2_500, bad_span, bad_pattern);
        crate::cases::check(
            SOURCE,
            case,
            &Err(OperatorFault::InvalidSpan),
            &test_streams::output(&mut work, 1),
        );
        test_streams::check_pattern_site(2_500, bad_pattern);
        assert!(matches!(work.worker.rows(1.into()), NodeRows::Absent));
    }
}

#[test]
fn refused_filter_has_no_partial_answer() {
    for (case, size, fault, has_tail) in [
        (
            "a_faulting_tail_is_fed_every_row_its_input_makes",
            10,
            5,
            false,
        ),
        (
            "a_fault_mid_chunk_keeps_the_rows_before_it",
            1_024,
            700,
            false,
        ),
        (
            "a_stopped_stage_before_the_tail_ends_the_heads_rows",
            2_500,
            100,
            true,
        ),
    ] {
        let mut w = test_streams::fault_program(size, usize::MAX, fault, has_tail);
        let tail = u32::from(has_tail) + 1;
        let error = test_streams::output(&mut w, tail).unwrap_err();
        assert!(matches!(w.worker.rows(tail.into()), NodeRows::Absent));
        assert!(
            matches!(&error,OperatorFault::InvalidPattern(detail) if detail.pattern.as_ref()=="[" && detail.reason.as_ref().contains("unclosed character class")),
            "{error:?}"
        );
        let source = test_streams::output(&mut w, 0).unwrap();
        assert_eq!(source.len(), size);
        assert_eq!(test_streams::text(&mut w, source[fault][3]), b"[");
        assert!(matches!(w.worker.rows(1.into()), NodeRows::Absent));
        crate::cases::check(
            SOURCE,
            case,
            &(size, u64::try_from(fault).unwrap()),
            &(source.len(), source[fault][0]),
        );
    }
}

#[test]
fn malformed_join_precedes_later_work() {
    for (case, middle_fault) in [
        (
            "a_probes_hard_fault_comes_before_a_later_stages_preparation_fault",
            false,
        ),
        ("a_probe_hard_fault_after_a_later_stage_stopped_wins", true),
    ] {
        let root = if middle_fault {
            test_streams::equals("name", "late")
        } else {
            crate::run::service_test::all_selected()
        };
        let mut calls = vec![
            (root, vec![relation()]),
            (
                test_streams::join("name", "missing99", &[("node", "l", "node")]),
                vec![node(0), relation()],
            ),
            (test_streams::project(&["missing50"]), vec![node(1)]),
        ];
        if middle_fault {
            calls.push((
                test_streams::extend(vec![("one", number(1))]),
                vec![node(2)],
            ));
        }
        let count = if middle_fault { 1_024_usize } else { 2 };
        let mut work = test_streams::file(
            crate::run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &calls,
            &["a", "b", "late"],
            (0..count).map(|i| {
                (
                    if middle_fault && i >= 900 {
                        "late"
                    } else if !middle_fault && i == 1 {
                        "b"
                    } else {
                        "a"
                    },
                    0,
                )
            }),
            Off,
        )
        .unwrap();
        let last = u32::try_from(calls.len() - 1).unwrap();
        let refusal = test_streams::output(&mut work, last).unwrap_err();
        let OperatorFault::NoColumnNamed(detail) = &refusal else {
            panic!("{refusal:?}");
        };
        let bad = detail.name.as_ref();
        crate::cases::check(SOURCE, case, &"missing50", &bad);
        // Downstream static validation takes precedence, but the independently demanded upstream faults too.
        let selected_rows = test_streams::output(&mut work, 0).unwrap();
        assert_eq!(selected_rows.len(), if middle_fault { 124 } else { 2 });
        let join_fault = test_streams::output(&mut work, 1).unwrap_err();
        assert!(
            matches!(&join_fault, OperatorFault::NoColumnNamed(join_detail) if join_detail.name.as_ref()=="missing99"),
            "{join_fault:?}"
        );
        assert!(matches!(work.worker.rows(1.into()), NodeRows::Absent));
    }
}

#[test]
fn upstream_probe_visits_all_pairs() {
    let names = (0..3_510_usize)
        .map(|n| {
            if n == 500 {
                "[".to_owned()
            } else {
                format!("n{n}")
            }
        })
        .collect::<Vec<_>>();
    let vocabulary = names.iter().map(String::as_str).collect::<Vec<_>>();
    let test = test_streams::select(PlanExpression::Call(FunctionCall {
        function: Function::Matches,
        arguments: vec![column("name"), column("name")],
    }));
    let calls = [
        (crate::run::service_test::all_selected(), vec![relation()]),
        (
            test_streams::join(
                "name",
                "name",
                &[
                    ("left", "l", "node"),
                    ("right", "r", "node"),
                    ("name", "l", "name"),
                ],
            ),
            vec![node(0), relation()],
        ),
        (test, vec![node(1)]),
    ];
    let mut w = test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &calls,
        &vocabulary,
        vocabulary.iter().flat_map(|spelling| [(*spelling, 1); 2]),
        Off,
    )
    .unwrap();
    let refused = test_streams::output(&mut w, 2).unwrap_err();
    assert!(
        matches!(&refused,OperatorFault::InvalidPattern(detail) if detail.pattern.as_ref()=="["),
        "{refused:?}"
    );
    let pairs = test_streams::output(&mut w, 1).unwrap();
    for (i, row) in pairs.iter().enumerate() {
        let j = u64::try_from(i).unwrap();
        assert_eq!(row[..2], [j / 2, (j / 4) * 2 + j % 2]);
    }
    crate::cases::check(
        SOURCE,
        "a_running_probe_reads_on_after_a_later_filter_faults_mid_chunk",
        &14_040,
        &pairs.len(),
    );
}

#[test]
fn unavailable_later_relation_is_unread() {
    let filter = test_streams::select(PlanExpression::Call(FunctionCall {
        function: Function::Matches,
        arguments: vec![column("name"), column("name")],
    }));
    let calls = [
        (filter, vec![relation()]),
        (
            test_streams::join("name", "name", &[("node", "l", "node")]),
            vec![relation(), node(0)],
        ),
        (test_streams::project(&["node"]), vec![node(1)]),
        (
            test_streams::join("node", "node", &[("out", "l", "node")]),
            vec![node(2), crate::prepare::types::PlanInput::Hosted(0.into())],
        ),
    ];
    let mut bad = test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &calls,
        &["["],
        [("[", 0)],
        Off,
    )
    .unwrap();
    let refusal = test_streams::output(&mut bad, 3).unwrap_err();
    let OperatorFault::InvalidPattern(detail) = refusal else {
        panic!("{refusal:?}");
    };
    let pattern = detail.pattern;
    assert!(matches!(bad.worker.rows(0.into()), NodeRows::Absent));
    let mut good = test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &calls,
        &["a"],
        [("a", 0)],
        Off,
    )
    .unwrap();
    assert_eq!(test_streams::output(&mut good, 2).unwrap(), [vec![0]]);
    assert_eq!(
        test_streams::output(&mut good, 3),
        Err(OperatorFault::Withheld(0.into()))
    );
    crate::cases::check(
        SOURCE,
        "a_later_probes_right_is_not_asked_after_a_stage_before_it_faults",
        &"[",
        &pattern.as_ref(),
    );
}
