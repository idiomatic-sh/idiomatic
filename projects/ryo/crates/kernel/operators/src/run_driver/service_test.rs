//! Exercise a recursive driver independently from the worker's normal stop policy.
use super::interface::RunDriverServicePort;
use crate::fact_selection::interface::FactSelectionServicePort;
use crate::file_run::interface::FileSessionServicePort as _;
use crate::file_run::service_test as files;
use crate::frame_owner::interface::FrameOwnerServicePort as _;
use crate::prefix::interface::PrefixServicePort as _;
use crate::prefix::types::{MatcherEvalStatus, PrefixResolution};
use crate::run::interface::RunServicePort;
use crate::run::service_test::Calls;
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;
use crate::test_tables::Store;
use crate::test_worker::Work;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorName,
    run::types::NodeTable, stops::types::StopAnswer, test_operations, test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::Presence;
use std::sync::Arc;

mod demand;

/// Refusing an inappropriate as-of request must leave a projection available to the driver.
#[test]
fn driver_preserves_frame_for_a_valid_request_after_rejecting_an_exclusion()
-> Result<(), OperatorFault> {
    let mut work = test_operations::workload(OperatorName::Project, 3, Off)?;
    let kit = Recorder::default();
    let facts = Recorder::default();
    let kernels = test_worker::kernels(crate::kernel_fixture::symbols(Off), Off);
    let functions = kernels.selected_functions().clone();
    check(
        &super::factory::new(
            kernels,
            crate::stops::factory::new(
                crate::stops::concepts::decision::factory::new(
                    crate::run_factory::evaluation(functions, &Off),
                    crate::stops::concepts::sets::factory::new(Off),
                    Off,
                ),
                work.worker.prefix().clone(),
                &Off,
            ),
            crate::run_factory::evaluator(Off),
            crate::fact_selection::factory::new(facts.clone(), crate::write_policy::factory::new),
            kit.clone(),
        ),
        &mut work,
        &kit,
        &facts,
    )
}

fn check<Tree, Words, W>(
    driver: &impl RunDriverServicePort<Store, Facts: FactSelectionServicePort<Kit = Recorder>>,
    work: &mut Work<Tree, Words, W>,
    kit: &Recorder,
    facts: &Recorder,
) -> Result<(), OperatorFault>
where
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    W: RunServicePort<Store>,
{
    assert_eq!(kit, &Calls("operators.run", 0));
    assert_eq!(driver.prefix().has_matchers(&work.plan), Presence::Absent);
    assert_eq!(driver.fact_reader().observer(), &Calls("operators.fill", 0));
    exercise_frame(driver, work, kit)?;
    assert_eq!(driver.fact_reader().observer(), &Calls("operators.fill", 2));
    assert_eq!(kit, &Calls("operators.run", 4));
    assert_eq!(facts, &Calls("operators.fill", 2));
    assert_eq!(facts, &Calls("operators.run", 0));
    assert_eq!(kit, &Calls("operators.fill", 0));
    check_exclusion(driver)?;
    // Each of the two fresh as-of frames acquires both source relations.
    assert_eq!(driver.fact_reader().observer(), &Calls("operators.fill", 6));
    check_matcher(driver)?;
    // Neither the known-empty prefix nor the rejected span acquires a relation.
    assert_eq!(facts, &Calls("operators.fill", 6));
    Ok(())
}

fn exercise_frame<D, Tree, Words, W>(
    driver: &D,
    work: &mut Work<Tree, Words, W>,
    kit: &Recorder,
) -> Result<(), OperatorFault>
where
    D: RunDriverServicePort<Store>,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    W: RunServicePort<Store>,
{
    let mut frame = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    files::project(
        &mut D::Demand::from((driver, frame.lend(), &mut work.input, &mut work.context)),
        &work.plan,
        work.node,
    );
    // The rejection, evaluation and cache hit all close a demand.
    assert_eq!(kit, &Calls("operators.run", 3));
    assert_eq!(kit, &Calls("operators.kernel.project", 1));
    let NodeTable::Materialized(original) = frame.table(work.node) else {
        panic!("projected rows were not published")
    };
    assert_eq!(original.rows_as_words(), [[0, 0], [0, 1], [1, 2]]);
    let counts = frame.counts();
    let temporary_count = frame.view().0.scratch.temporaries.len();
    assert_eq!(
        D::Demand::from((driver, frame.lend(), &mut work.input, &mut work.context))
            .stopped(&work.plan, work.node),
        StopAnswer::Proceed
    );
    assert_eq!(
        D::Demand::from((driver, frame.lend(), &mut work.input, &mut work.context))
            .as_of_excluding(&work.plan, u32::MAX.into(), &[]),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(
        D::Demand::from((driver, frame.lend(), &mut work.input, &mut work.context))
            .as_of_excluding(&work.plan, work.node, &[]),
        Err(OperatorFault::WrongOperation)
    );
    assert_eq!(kit, &Calls("operators.run", 3));
    assert_eq!(kit, &Calls("operators.kernel.project", 1));
    let NodeTable::Materialized(retained) = frame.table(work.node) else {
        panic!("rejection cleared the existing projection")
    };
    assert!(Arc::ptr_eq(original.as_ref(), retained.as_ref()));
    assert_eq!(counts.step_runs, frame.counts().step_runs);
    assert_eq!(counts.nodes_made, frame.counts().nodes_made);
    assert_eq!(temporary_count, frame.view().0.scratch.temporaries.len());
    frame.ended();
    frame.request_ended();
    assert!(matches!(frame.table(work.node), NodeTable::Absent));
    D::Demand::from((driver, frame.lend(), &mut work.input, &mut work.context))
        .run(&work.plan, work.node)?;
    assert_eq!(kit, &Calls("operators.kernel.project", 2));
    let NodeTable::Materialized(output) = frame.table(work.node) else {
        panic!("projected rows were not published")
    };
    assert_eq!(output.rows_as_words(), [[0, 0], [0, 1], [1, 2]]);
    frame.ended();
    frame.request_ended();
    Ok(())
}

fn check_exclusion<D>(driver: &D) -> Result<(), OperatorFault>
where
    D: RunDriverServicePort<Store>,
{
    let mut baseline = files::matcher()?;
    let mut control = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    D::Demand::from((
        driver,
        control.lend(),
        &mut baseline.input,
        &mut baseline.context,
    ))
    .as_of_excluding(&baseline.plan, baseline.node, &[])?;
    let NodeTable::Materialized(all_rows) = NodeTable::from((control.view().0, baseline.node))
    else {
        panic!("missing unfiltered keys");
    };
    // Distinct (file, key) groups have no defined visitation order.
    let mut pairs = all_rows.rows_as_words();
    pairs.sort_unstable();
    assert_eq!(pairs, [[0, 0], [1, 1], [2, 2]]);

    let mut work = files::matcher()?;
    let mut frame = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    files::seed_match(frame.lend().0, MatcherEvalStatus::HitsOwn);
    files::check(
        &mut D::Demand::from((driver, frame.lend(), &mut work.input, &mut work.context)),
        &work.plan,
        work.node,
    );
    let NodeTable::Materialized(rows) = NodeTable::from((frame.view().0, work.node)) else {
        panic!("missing retained keys");
    };
    assert_eq!(rows.rows_as_words(), [[0, 0], [2, 2]]);
    Ok(())
}

fn check_matcher<D>(driver: &D) -> Result<(), OperatorFault>
where
    D: RunDriverServicePort<Store>,
{
    let mut work = files::matcher()?;
    let mut frame = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    files::seed_match(frame.lend().0, MatcherEvalStatus::EmptyOwn);
    assert_eq!(driver.prefix().has_matchers(&work.plan), Presence::Present);
    {
        let mut service =
            D::Demand::from((driver, frame.lend(), &mut work.input, &mut work.context));
        assert_eq!(
            service.is_known_empty(&work.plan, 0.into()),
            Presence::Present
        );
        assert!(matches!(
            service.try_materialize(&work.plan, 0.into()),
            Ok(PrefixResolution::Ready(NodeTable::Empty))
        ));
        assert_eq!(service.run(&work.plan, 0.into()), Ok(()));
        assert_eq!(service.stopped(&work.plan, 0.into()), StopAnswer::Empty);
    }
    // A live hit requires source bytes for the token's nonempty span.
    frame.lend().0.scratch.prefix.as_mut().unwrap().states[0].status = MatcherEvalStatus::HitsOwn;
    let mut service = D::Demand::from((driver, frame.lend(), &mut work.input, &mut work.context));
    assert_eq!(
        service.is_known_empty(&work.plan, 0.into()),
        Presence::Absent
    );
    assert_eq!(
        service.try_materialize(&work.plan, 0.into()),
        Err(OperatorFault::InvalidSpan)
    );
    Ok(())
}
