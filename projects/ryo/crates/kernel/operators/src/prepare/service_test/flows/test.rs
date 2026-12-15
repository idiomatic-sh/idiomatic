//! Exercise the historical dependency topologies with the whole-node planner and worker.
#![cfg(test)]
use crate::cases::check;
use crate::prepare::service as preparing;
use crate::run::service as running;
use crate::test_streams::{
    all_selected, defines_shape, file, join, node, output, project, relation,
};
use crate::{
    CaptureArguments, CaptureSeparator, CountedRows, GroupCountArguments, LogicalNode, NodeTable,
    OperatorCall, OperatorFault, PlanInput, PlanInputList, Prepare as _, Resources as _,
    SetArguments, StepInputs, StepScope,
};
use instrumentation::Off;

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
    crate::test_worker::Work<
        Off,
        impl ryo_tree::tree_read::interface::TreeReadServicePort + use<>,
        impl ryo_symbols::intern::interface::InternServicePort + use<>,
        impl ryo_operators::prefix::interface::PrefixServicePort + use<>,
    >,
    OperatorFault,
> {
    file(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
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
    output(&mut worker(steps)?, ordinal)
}

/// Exercise an actual rule emission and both sides of a shared intermediate.
fn emitted(
    steps: &[Step],
    roots: &[u32],
) -> Result<
    crate::test_worker::Work<
        Off,
        impl ryo_tree::tree_read::interface::TreeReadServicePort + use<>,
        impl ryo_symbols::intern::interface::InternServicePort + use<>,
        impl ryo_operators::prefix::interface::PrefixServicePort + use<>,
    >,
    OperatorFault,
> {
    let mut work = worker(steps)?;
    let mut logical = preparing::logical_program();
    preparing::input(&mut logical, relation(), defines_shape());
    for (call, inputs) in steps {
        let _id = preparing::node(
            &mut logical,
            LogicalNode {
                call,
                inputs: PlanInputList(inputs),
                scope: StepScope::PerFile,
            },
        );
    }
    for (rule, &root) in (0_u32..).zip(roots) {
        preparing::emit(&mut logical, rule.into(), root.into(), 0.into());
    }
    work.plan = crate::PrepareService::new(
        crate::test_worker::kernels(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        Off,
    )
    .prepare(&logical, &[], work.context.symbols())?;
    for rule in 0..u32::try_from(roots.len()).unwrap() {
        assert!(
            !preparing::rule_demands(&work.plan, rule.into()).is_empty(),
            "emitted root requires Defines"
        );
    }
    Ok(work)
}

#[test]
fn succeeds() -> Result<(), OperatorFault> {
    let unary = [
        (capture(), vec![relation()]),
        (all_selected(), vec![node(0)]),
    ];
    check(
        SOURCE,
        "a_capture_read_by_one_filter_streams",
        &captured_rows(),
        &result(&unary, 1)?,
    );
    let counted = vec![vec![0, 2], vec![1, 1]];
    check(
        SOURCE,
        "a_node_that_is_no_streaming_stage_is_held",
        &counted,
        &result(
            &[(count(), vec![relation()]), (all_selected(), vec![node(0)])],
            1,
        )?,
    );
    check(
        SOURCE,
        "a_node_read_by_a_blocking_kernel_is_held",
        &counted,
        &result(
            &[(capture(), vec![relation()]), (count(), vec![node(0)])],
            1,
        )?,
    );
    let two = [
        (capture(), vec![relation()]),
        (all_selected(), vec![node(0)]),
        (all_selected(), vec![node(0)]),
    ];
    {
        let mut work = emitted(&two, &[2, 1])?;
        let first = output(&mut work, 1)?;
        let before = u64::from(running::counts(&work.worker).step_runs);
        let second = output(&mut work, 2)?;
        let after = u64::from(running::counts(&work.worker).step_runs);
        check(
            SOURCE,
            "a_node_with_two_readers_is_held",
            &(captured_rows(), captured_rows(), 1),
            &(first, second, after - before),
        );
    }
    {
        let mut work = emitted(&unary, &[1, 0])?;
        let tail = output(&mut work, 1)?;
        let middle = output(&mut work, 0)?;
        check(
            SOURCE,
            "an_emitted_middle_node_is_held",
            &(captured_rows(), captured_rows()),
            &(middle, tail),
        );
    }
    {
        let mut work = worker(&unary)?;
        running::protect(&mut work.worker, &[0.into()]);
        let tail = output(&mut work, 1)?;
        let NodeTable::Materialized(held) = running::table(&work.worker, 0.into()) else {
            panic!("protected producer is absent")
        };
        check(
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
            (all_selected(), vec![relation()]),
            (capture(), vec![relation()]),
            (
                join("name", "x", &[("node", "l", "node")]),
                vec![node(0), node(1)],
            ),
        ],
        2,
    )?;
    check(
        SOURCE,
        "a_node_read_as_a_probes_right_is_held",
        &vec![vec![0], vec![0], vec![1], vec![2], vec![2]],
        &joined,
    );
    let distinct = result(
        &[
            (capture(), vec![relation()]),
            (project(&["name"]), vec![node(0)]),
            (all_selected(), vec![node(1)]),
        ],
        2,
    )?;
    check(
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
        (capture(), vec![relation()]),
        (intersection.clone(), vec![node(0), relation()]),
        (all_selected(), vec![node(1)]),
    ];
    let missing = result(&source, 2);
    assert!(
        matches!(missing,Err(OperatorFault::NoColumnNamed(detail)) if detail.name.as_ref()=="x"),
        "the original right side has no capture column"
    );
    let equal = [
        (capture(), vec![relation()]),
        (intersection, vec![node(0), node(0)]),
        (all_selected(), vec![node(1)]),
    ];
    check(
        SOURCE,
        "a_probe_dropping_repeats_streams_only_as_a_tail",
        &captured_rows(),
        &result(&equal, 2)?,
    );
    Ok(())
}
