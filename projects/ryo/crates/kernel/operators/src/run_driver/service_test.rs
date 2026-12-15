//! Exercise a recursive driver independently from the worker's normal stop policy.
use super::factory;
use super::interface::RunDriverServicePort as _;
use crate::prefix::interface::PrefixServicePort as _;
use crate::run::interface::RunServicePort as _;
use crate::test_tables::Store;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{compare::types::FunctionItems, run::types::FileBuffers};
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorName,
    run::types::NodeTable, stops::types::StopAnswer, test_operations, test_worker,
};
use instrumentation::Off;
use ryo_tree::tree_read::types::Presence;
use std::sync::Arc;

/// Refusing an inappropriate as-of request must leave a projection available to the driver.
#[test]
fn driver_preserves_frame_for_a_valid_request_after_rejecting_an_exclusion()
-> Result<(), OperatorFault> {
    let mut work = test_operations::workload(OperatorName::Project, 3, Off)?;
    let driver = factory::new(
        test_worker::kernels(ryo_symbols::factory::new(Off), Off),
        crate::stops::factory::new(
            FunctionItems,
            work.worker.prefix().clone(),
            crate::builder::globs(&Off),
            Off,
        ),
        crate::run::concepts::evaluate::factory::new(Off),
        Off,
    );
    assert_eq!(driver.prefix().has_matchers(&work.plan), Presence::Absent);
    let frame = &mut FileBuffers::from(Store::<false>::default());
    driver.run(
        &work.plan,
        work.node,
        frame,
        &mut work.input,
        &mut work.context,
    )?;
    let NodeTable::Materialized(original) = frame.table(work.node) else {
        panic!("projected rows were not published")
    };
    assert_eq!(original.rows_as_words(), [[0, 0], [0, 1], [1, 2]]);
    let counts = frame.counts();
    let temporary_count = frame.scratch.temporaries.len();
    assert_eq!(
        driver.stopped(
            &work.plan,
            work.node,
            frame,
            &mut work.input,
            &mut work.context
        ),
        StopAnswer::Proceed
    );
    assert_eq!(
        driver.as_of_excluding(
            &work.plan,
            u32::MAX.into(),
            &[],
            frame,
            &mut work.input,
            &mut work.context
        ),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(
        driver.as_of_excluding(
            &work.plan,
            work.node,
            &[],
            frame,
            &mut work.input,
            &mut work.context
        ),
        Err(OperatorFault::WrongOperation)
    );
    let NodeTable::Materialized(retained) = frame.table(work.node) else {
        panic!("rejection cleared the existing projection")
    };
    assert!(Arc::ptr_eq(original.as_ref(), retained.as_ref()));
    assert_eq!(counts.step_runs, frame.counts().step_runs);
    assert_eq!(counts.nodes_made, frame.counts().nodes_made);
    assert_eq!(temporary_count, frame.scratch.temporaries.len());
    frame.ended();
    frame.request_ended();
    assert!(matches!(frame.table(work.node), NodeTable::Absent));
    driver.run(
        &work.plan,
        work.node,
        frame,
        &mut work.input,
        &mut work.context,
    )?;
    let NodeTable::Materialized(output) = frame.table(work.node) else {
        panic!("projected rows were not published")
    };
    assert_eq!(output.rows_as_words(), [[0, 0], [0, 1], [1, 2]]);
    frame.ended();
    frame.request_ended();
    Ok(())
}
