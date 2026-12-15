//! Exercise a recursive driver independently from the worker's normal stop policy.
use super::factory;
use super::interface::RunDriverServicePort as _;
use crate::prefix::interface::PrefixServicePort as _;
use crate::run::interface::{FrameAccess as _, RunServicePort as _, WorkerFrameServicePort as _};
use crate::test_dispatch::Proceed;
use crate::{NodeTable, OperatorFault, OperatorName, StopAnswer, test_operations, test_worker};
use instrumentation::Off;
use ryo_tree::tree_read::types::Presence;

/// Refusing an inappropriate as-of request must leave a projection available to the driver.
#[test]
fn driver_preserves_frame_for_a_valid_request_after_rejecting_an_exclusion()
-> Result<(), OperatorFault> {
    let mut work = test_operations::workload(OperatorName::Project, 3, Off)?;
    let driver = factory::new(
        test_worker::kernels(ryo_symbols::factory::new(Off), Off),
        Proceed(work.worker.prefix().clone()),
        Off,
    );
    assert_eq!(driver.prefix().has_matchers(&work.plan), Presence::Absent);
    let frame = work.worker.frame_mut();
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
            work.node,
            &[],
            frame,
            &mut work.input,
            &mut work.context
        ),
        Err(OperatorFault::WrongOperation)
    );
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
    Ok(())
}
