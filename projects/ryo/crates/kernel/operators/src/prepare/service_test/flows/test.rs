//! Exercise the historical dependency topologies with the whole-node planner and worker.
#![cfg(test)]
use crate::cases;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::operands::types::CaptureSeparator;
use crate::operands::types::CountedRows;
use crate::operands::types::StepInputs;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::CaptureArguments;
use crate::operator_catalog::types::GroupCountArguments;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::SetArguments;
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::interface::PrepareServicePort as _;
use crate::prepare::types::LogicalNode;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::PlanInput;
use crate::prepare::types::PlanInputList;
use crate::prepare::types::RuleDemands;
use crate::prepare::types::StepScope;
use crate::run::interface::RunServicePort;
use crate::run::types::NodeTable;
use crate::test_streams;
use crate::test_streams::node;
use crate::test_tables::Store;
use crate::test_worker::Work;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;

const SOURCE: &str =
    "crates/ryo/crates/operators/src/domain/physical_plan/service_test/flows_test.rs";
type Step = (OperatorCall, Vec<PlanInput<'static>>);

fn capture() -> OperatorCall {
    OperatorCall::Capture(CaptureArguments {
        from: 0.into(),
        path: "name".to_owned().into(),
        pattern: "{x}".to_owned().into(),
        captures: vec!["x".to_owned().into()],
        separator: CaptureSeparator::Unwritten,
    })
}

fn count() -> OperatorCall {
    OperatorCall::GroupCount(GroupCountArguments {
        from: 0.into(),
        keys: vec!["name".to_owned().into()],
        count: "count".to_owned().into(),
        distinct: CountedRows::Every,
    })
}

fn worker(
    steps: &[Step],
) -> Result<
    Work<
        impl TreeReadServicePort + use<>,
        impl InternServicePort + use<>,
        impl RunServicePort<Store> + use<>,
    >,
    OperatorFault,
> {
    test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        steps,
        &["alpha", "beta"],
        [("alpha", 4), ("beta", 5), ("alpha", 6)],
        Off,
    )
}

/// Names are seeded before input creation; the capture appends the same name ID.
fn captured_rows() -> Vec<Vec<u64>> {
    vec![
        vec![0, 0, 0, 0, 0, 0, 4, 0],
        vec![1, 1, 1, 1, 1, 0, 5, 1],
        vec![2, 0, 0, 0, 2, 0, 6, 0],
    ]
}

fn result(steps: &[Step], ordinal: u32) -> Result<Vec<Vec<u64>>, OperatorFault> {
    test_streams::output(&mut worker(steps)?, ordinal)
}

/// Exercise an actual rule emission and both sides of a shared intermediate.
fn emitted(
    steps: &[Step],
    roots: &[u32],
) -> Result<
    Work<
        impl TreeReadServicePort + use<>,
        impl InternServicePort + use<>,
        impl RunServicePort<Store> + use<>,
    >,
    OperatorFault,
> {
    let mut work = worker(steps)?;
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    builder.input(
        &mut logical,
        test_streams::relation(),
        test_streams::defines_shape(),
    );
    for (call, inputs) in steps {
        let _id = builder.node(
            &mut logical,
            LogicalNode {
                call,
                inputs: PlanInputList(inputs),
                scope: StepScope::PerFile,
            },
        );
    }
    for (rule, &root) in (0_u32..).zip(roots) {
        builder.emit(&mut logical, rule.into(), root.into(), 0.into());
    }
    work.plan = crate::run_factory::planner(
        crate::test_worker::kernels(crate::kernel_fixture::symbols(Off), Off),
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    )
    .prepare(&logical, &[], work.context.symbols())?;
    for rule in 0..u32::try_from(roots.len()).unwrap() {
        assert!(
            !RuleDemands::from((&work.plan, rule.into())).0.is_empty(),
            "emitted root requires Defines"
        );
    }
    Ok(work)
}

#[test]
fn succeeds() -> Result<(), OperatorFault> {
    let unary = [
        (capture(), vec![test_streams::relation()]),
        (test_streams::all_selected(), vec![node(0)]),
    ];
    cases::check(
        SOURCE,
        "a_capture_read_by_one_filter_streams",
        &captured_rows(),
        &result(&unary, 1)?,
    );
    let counted = vec![vec![0, 2], vec![1, 1]];
    cases::check(
        SOURCE,
        "a_node_that_is_no_streaming_stage_is_held",
        &counted,
        &result(
            &[
                (count(), vec![test_streams::relation()]),
                (test_streams::all_selected(), vec![node(0)]),
            ],
            1,
        )?,
    );
    cases::check(
        SOURCE,
        "a_node_read_by_a_blocking_kernel_is_held",
        &counted,
        &result(
            &[
                (capture(), vec![test_streams::relation()]),
                (count(), vec![node(0)]),
            ],
            1,
        )?,
    );
    let two = [
        (capture(), vec![test_streams::relation()]),
        (test_streams::all_selected(), vec![node(0)]),
        (test_streams::all_selected(), vec![node(0)]),
    ];
    {
        let mut work = emitted(&two, &[2, 1])?;
        let first = test_streams::output(&mut work, 1)?;
        let before = u64::from(work.worker.counts().step_runs);
        let second = test_streams::output(&mut work, 2)?;
        let after = u64::from(work.worker.counts().step_runs);
        cases::check(
            SOURCE,
            "a_node_with_two_readers_is_held",
            &(captured_rows(), captured_rows(), 1),
            &(first, second, after - before),
        );
    }
    {
        let mut work = emitted(&unary, &[1, 0])?;
        let tail = test_streams::output(&mut work, 1)?;
        let middle = test_streams::output(&mut work, 0)?;
        cases::check(
            SOURCE,
            "an_emitted_middle_node_is_held",
            &(captured_rows(), captured_rows()),
            &(middle, tail),
        );
    }
    {
        let mut work = worker(&unary)?;
        work.worker.protect(&[0.into()]);
        let tail = test_streams::output(&mut work, 1)?;
        let NodeTable::Materialized(held) = work.worker.table(0.into()) else {
            panic!("protected producer is absent")
        };
        cases::check(
            SOURCE,
            "a_held_middle_node_is_held",
            &(captured_rows(), captured_rows()),
            &(held.rows_as_words(), tail),
        );
    }
    probes_and_distinct()
}

fn probes_and_distinct() -> Result<(), OperatorFault> {
    let joined = result(
        &[
            (test_streams::all_selected(), vec![test_streams::relation()]),
            (capture(), vec![test_streams::relation()]),
            (
                test_streams::join("name", "x", &[("node", "l", "node")]),
                vec![node(0), node(1)],
            ),
        ],
        2,
    )?;
    cases::check(
        SOURCE,
        "a_node_read_as_a_probes_right_is_held",
        &vec![vec![0], vec![0], vec![1], vec![2], vec![2]],
        &joined,
    );
    let distinct = result(
        &[
            (capture(), vec![test_streams::relation()]),
            (test_streams::project(&["name"]), vec![node(0)]),
            (test_streams::all_selected(), vec![node(1)]),
        ],
        2,
    )?;
    cases::check(
        SOURCE,
        "a_projection_dropping_repeats_streams_only_as_a_tail",
        &vec![vec![0], vec![1]],
        &distinct,
    );
    let intersection = OperatorCall::Intersection(SetArguments {
        left: 0.into(),
        right: 1.into(),
        written_inputs: StepInputs(vec![0.into(), 1.into()]),
    });
    let source = [
        (capture(), vec![test_streams::relation()]),
        (
            intersection.clone(),
            vec![node(0), test_streams::relation()],
        ),
        (test_streams::all_selected(), vec![node(1)]),
    ];
    let missing = result(&source, 2);
    assert!(
        matches!(missing,Err(OperatorFault::NoColumnNamed(detail)) if detail.name.as_ref()=="x"),
        "the original right side has no capture column"
    );
    let equal = [
        (capture(), vec![test_streams::relation()]),
        (intersection, vec![node(0), node(0)]),
        (test_streams::all_selected(), vec![node(1)]),
    ];
    cases::check(
        SOURCE,
        "a_probe_dropping_repeats_streams_only_as_a_tail",
        &captured_rows(),
        &result(&equal, 2)?,
    );
    Ok(())
}
