//! Exercise actual per-worker observations, sparse rule identities, and indexed grammar bits.
#![cfg(test)]
use crate::cases;
use crate::compare::types::Function;
use crate::compare::types::FunctionCall;
use crate::compare::types::PlanExpression;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::file_run::interface::FileSessionServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::UnionArguments;
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::interface::PrepareServicePort as _;
use crate::prepare::types::LogicalNode;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::PlanInput;
use crate::prepare::types::PlanInputList;
use crate::prepare::types::RuleDemands;
use crate::prepare::types::StepScope;
use crate::run::interface::RunServicePort as _;
use crate::run::types::NodeTable;
use crate::test_streams;
use crate::test_streams::{column, literal};
use crate::test_tables::{PORTS, PortCall, TestTable};
use crate::test_worker;
use crate::test_worker::Inputs;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::Presence;
use std::sync::Arc;

const COUNTS: &str =
    "crates/ryo/crates/operators/src/domain/physical_plan/types/node_counters/value_test.rs";
const RULE: &str =
    "crates/ryo/crates/operators/src/domain/physical_plan/types/rule_ordinal/value_test.rs";

fn observe(recorder: &Recorder, source: &[&str], target: &str) -> usize {
    let calls = [(
        test_streams::select(PlanExpression::Call(FunctionCall {
            function: Function::StartsWith,
            arguments: vec![column("name"), literal(target)],
        })),
        vec![test_streams::relation()],
    )];
    let mut work = test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &calls,
        &["a", "b"],
        source.iter().map(|&name| (name, 1)),
        recorder.clone(),
    )
    .unwrap();
    test_streams::output(&mut work, 0).unwrap().len()
}

fn counts(recorder: &Recorder) -> Vec<(u64, u64, u64)> {
    let mut totals = recorder
        .snapshot()
        .unwrap()
        .threads
        .values()
        .map(|worker| {
            let point = &worker.points["operators.kernel.select"];
            (
                point.calls,
                point.counts["rows_in"],
                point.counts["rows_out"],
            )
        })
        .collect::<Vec<_>>();
    totals.sort_unstable();
    totals
}

#[test]
fn making_and_empty_output() {
    let joined = Recorder::default();
    let source = ["a", "b", "a", "b"];
    assert_eq!(observe(&joined, &source, "a"), 2);
    let first = counts(&joined);
    assert_eq!(observe(&joined, &source, "z"), 0);
    cases::check(
        COUNTS,
        "a_making_with_no_row_takes_its_span_as_empty_time",
        &(vec![(1, 4, 2)], vec![(2, 8, 2)]),
        &(first, counts(&joined)),
    );
    let stages = Recorder::default();
    assert_eq!(observe(&stages, &["a"; 3], "b"), 0);
    assert_eq!(observe(&stages, &["a"; 5], "a"), 5);
    cases::check(
        COUNTS,
        "a_chain_stage_takes_the_time_before_its_making",
        &vec![(2, 8, 5)],
        &counts(&stages),
    );
}

#[test]
fn separate_worker_observations() {
    let joined = Recorder::default();
    std::thread::scope(|scope| {
        let _first = scope.spawn(|| assert_eq!(observe(&joined, &["a", "b", "b", "b"], "a"), 1));
        let _other = scope.spawn(|| {
            assert_eq!(observe(&joined, &["a"; 4], "b"), 0);
            assert_eq!(observe(&joined, &["a"; 4], "a"), 4);
        });
    });
    cases::check(
        COUNTS,
        "merged_counts_add_up",
        &vec![(1, 4, 1), (2, 8, 4)],
        &counts(&joined),
    );
}

#[test]
fn authored_rule_ordinals_reach_only_their_roots() {
    let calls = [(test_streams::all_selected(), vec![test_streams::relation()])];
    let mut work = test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &calls,
        &["a"],
        [("a", 1)],
        Off,
    )
    .unwrap();
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut authored = LogicalProgram::default();
    builder.input(
        &mut authored,
        test_streams::relation(),
        test_streams::defines_shape(),
    );
    let root = builder.node(
        &mut authored,
        LogicalNode {
            call: &calls[0].0,
            inputs: PlanInputList(&calls[0].1),
            scope: StepScope::PerFile,
        },
    );
    for ordinal in [4_u32, 5, u32::MAX] {
        builder.emit(&mut authored, ordinal.into(), root, 0.into());
    }
    let plan = crate::run_factory::planner(
        test_worker::kernels(crate::kernel_fixture::symbols(Off), Off),
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    )
    .prepare(&authored, &[], work.context.symbols())
    .unwrap();
    let count = |id: u32| RuleDemands::from((&plan, id.into())).0.len();
    cases::check(
        RULE,
        "the_next_rule_is_the_one_after",
        &[0, 1, 1, 0],
        &[count(3), count(4), count(5), count(6)],
    );
    cases::check(
        RULE,
        "the_last_place_stays_the_last",
        &[0, 1, 0],
        &[count(u32::MAX - 1), count(u32::MAX), count(0)],
    );
}

#[test]
fn kind_presence_from_written_tree() {
    let cases = [
        (
            "crates/ryo/crates/operators/src/domain/table_scratch/service_test.rs",
            &[3_u16, 64][..],
            &[
                (
                    3,
                    "a_kind_of_the_first_word_is_in_the_set",
                    Presence::Present,
                ),
                (
                    64,
                    "a_kind_of_a_later_word_is_in_the_set",
                    Presence::Present,
                ),
                (
                    4,
                    "a_kind_the_mask_does_not_hold_is_out_of_the_set",
                    Presence::Absent,
                ),
                (
                    500,
                    "a_kind_beyond_the_mask_is_out_of_the_set",
                    Presence::Absent,
                ),
            ][..],
        ),
        (
            "crates/ryo/crates/operators/src/domain/table_scratch/service_test/kind_set/test.rs",
            &[2][..],
            &[
                (2, "a_kind_is_in_the_set_by_its_bit", Presence::Present),
                (3, "a_kind_whose_bit_is_clear_is_out", Presence::Absent),
                (130, "a_kind_beyond_the_mask_is_out", Presence::Absent),
            ][..],
        ),
    ];
    for (source, input, queries) in cases {
        let mut tree = crate::run_factory::empty_tree();
        let builder = tree.writer(usize::from(input.iter().max().copied().unwrap() + 1).into());
        for &kind in input {
            builder.enter_node(kind.into(), 0.into(), 0.into());
        }
        for _ in input {
            builder.leave_node(1.into());
        }
        let read = builder.finished();
        for &(query, label, expected) in queries {
            cases::check(source, label, &expected, &read.presence_of(query.into()));
        }
    }
}

/// A consumer still needs the declared schema when its producer is known empty.
/// The temporary belongs to the Union and returns to the store before end-of-file.
#[test]
fn empty_producer_reuses_its_shape_and_releases_the_input() -> Result<(), OperatorFault> {
    let shape = crate::test_dispatch::numeric_shape(1);
    let empty = TestTable::from_rows(&shape, &[]);
    let right = TestTable::from_rows(&shape, &[&[23], &[41]]);
    let union = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let mut work = test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (
                &test_streams::project(&["0"]),
                &[PlanInput::Supplied(0.into())],
            ),
            (
                &union,
                &[PlanInput::Node(0.into()), PlanInput::Supplied(1.into())],
            ),
        ],
        &[shape.clone(), shape],
        vec![empty, right.clone()],
        Off,
    )?;
    let mut inputs = Inputs::<_, true>::from(work.input);
    let mut worker = crate::test_dispatch::traced(&work.worker, Off);
    for prepares in [1, 0] {
        let _old = PORTS.replace(Some(vec![]));
        let outcome = worker.file()(&mut inputs, &mut work.context).run(&work.plan, work.node);
        let calls = PORTS.take().expect("started empty-input trace");
        outcome?;
        let NodeTable::Materialized(result) = worker.table(work.node) else {
            panic!("union lost the right source");
        };
        assert_eq!(result.rows_as_words(), [[23], [41]]);
        assert!(matches!(worker.table(0.into()), NodeTable::Empty));
        assert_eq!(
            calls
                .iter()
                .filter(|call| **call == PortCall::Prepare)
                .count(),
            prepares
        );
        assert!(calls.iter().any(|call| {
            matches!(call, PortCall::Release(address) if calls.contains(&PortCall::Read(*address)) && *address != Arc::as_ptr(right.as_ref()).addr())
        }));
        assert_eq!(worker.as_ref().pooled_tables(), 1);
        drop(result);
        worker.ended();
    }
    Ok(())
}

/// A failing second row leaves its projected prefix private and recycles only the writer.
#[test]
fn select_fault_recycles_the_writer_without_releasing_the_provider() -> Result<(), OperatorFault> {
    let shape: Shape = ["word", "pattern"]
        .map(|name| ShapeColumn {
            name: name.to_owned().into(),
            kind: CellKind::Symbol,
        })
        .to_vec()
        .into();
    let selection = test_streams::select(PlanExpression::Call(FunctionCall {
        function: Function::Matches,
        arguments: vec![column("word"), column("pattern")],
    }));
    let mut work = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &selection,
        [PlanInput::Supplied(0.into())],
        std::slice::from_ref(&shape),
        vec![],
        Off,
    )?;
    let [subject, matching, invalid] = ["abcd", "^a", "["].map(|value| {
        u64::from(u32::from(
            work.context
                .dictionaries
                .intern(&mut work.context.dictionary, value.as_bytes().into()),
        ))
    });
    let source = TestTable::from_rows(&shape, &[&[subject, matching], &[subject, invalid]]);
    let address = Arc::as_ptr(source.as_ref()).addr();
    work.input.tables.push(source);
    let mut inputs = Inputs::<_, true>::from(work.input);
    let mut worker = crate::test_dispatch::traced(&work.worker, Off);
    let _old = PORTS.replace(Some(vec![]));
    let outcome = worker.file()(&mut inputs, &mut work.context).run(&work.plan, work.node);
    let calls = PORTS.take().expect("started failing select trace");
    assert!(matches!(outcome, Err(OperatorFault::InvalidPattern(_))));
    assert!(matches!(worker.table(work.node), NodeTable::Absent));
    assert!(calls.contains(&PortCall::Read(address)));
    assert!(!calls.contains(&PortCall::Release(address)));
    assert_eq!(
        calls
            .iter()
            .filter(|call| matches!(call, PortCall::Release(_)))
            .count(),
        1
    );
    assert_eq!(worker.as_ref().pooled_tables(), 1);
    Ok(())
}
