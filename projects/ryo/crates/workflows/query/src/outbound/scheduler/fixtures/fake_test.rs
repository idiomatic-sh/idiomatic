//! Runs the shared `SchedulerOutboundPort` contract and error proofs against [`SchedulerFake`] and
//! [`FailingSchedulerFake`].
use super::super::super::errors::SchedulerError;
use super::super::super::interface::{
    OwnerRunServicePort as _, SchedulerOutboundPort, SpreadRunServicePort as _,
};
use super::super::super::types::ScheduledJobs;
use super::super::super::types::WorkerCount;
use super::{FailingSchedulerFake, SchedulerFake};

#[test]
fn passes_contract() {
    crate::outbound::scheduler::fixtures::contract::check(&SchedulerFake::with_workers(
        WorkerCount::from(4_u32),
    ));
}

#[test]
fn zero_workers_and_failing_fake_cover_every_error_variant() {
    let zero = SchedulerFake::with_workers(WorkerCount::from(0_u32));
    let no_workers =
        <SchedulerFake as SchedulerOutboundPort>::SpreadSession::from((&zero, |_number, value| {
            value
        }))
        .spread(ScheduledJobs(vec![1_u32]))
        .expect_err("zero workers returns NoWorkers");
    assert_eq!(no_workers, SchedulerError::NoWorkers);
    assert_eq!(
        no_workers.to_string(),
        "no worker was given to run the jobs on"
    );

    let failing = FailingSchedulerFake::unavailable();
    let unavailable =
        <FailingSchedulerFake as SchedulerOutboundPort>::OwnerSession::from((&failing, || 1_u32))
            .on_owner()
            .expect_err("failing fake returns Unavailable");
    match &unavailable {
        SchedulerError::Unavailable { reason } => {
            assert_eq!(reason.as_ref(), "the fake was told to fail");
            assert_eq!(
                unavailable.to_string(),
                "cannot start workers: the fake was told to fail"
            );
        }
        SchedulerError::NoWorkers => panic!("expected Unavailable"),
    }
}
