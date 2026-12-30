//! Crate-visible factory constructing `BatchService` behind `BatchServicePort`.

use super::interface::BatchServicePort;
use super::service::{BatchEnv, BatchService};
use super::types::{MultiWorkBatch, MultiWorkerSummary, SingleWorkBatch, SingleWorkerSummary};
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use instrumentation::Instruments;
use ryo_operators::compare::interface::CompareServicePort;
use std::marker::PhantomData;

/// Static environment binding cache, single/multi schedulers, Stage-2 compare, and instrumentation.
struct WiredBatchEnv<C, SS, MS, CM, I>(PhantomData<fn(C, SS, MS, CM, I)>);

impl<C, SS, MS, CM, I> BatchEnv for WiredBatchEnv<C, SS, MS, CM, I>
where
    C: CacheOutboundPort + Send + Sync,
    SS: SchedulerOutboundPort<SingleWorkBatch, Output = SingleWorkerSummary> + Send + Sync,
    MS: SchedulerOutboundPort<MultiWorkBatch, Output = MultiWorkerSummary> + Send + Sync,
    CM: CompareServicePort + Send + Sync,
    I: Instruments + Send + Sync,
{
    type Cache = C;
    type SingleScheduler = SS;
    type MultiScheduler = MS;
    type Compare = CM;
    type Instruments = I;
}

/// Construct a [`BatchServicePort`] wired with cache, schedulers, compare executor, and instrumentation.
pub(crate) fn new<C, SS, MS, CM, I>(
    cache: C,
    single_scheduler: SS,
    multi_scheduler: MS,
    compare: CM,
    instruments: I,
) -> impl BatchServicePort
where
    C: CacheOutboundPort + Send + Sync,
    SS: SchedulerOutboundPort<SingleWorkBatch, Output = SingleWorkerSummary> + Send + Sync,
    MS: SchedulerOutboundPort<MultiWorkBatch, Output = MultiWorkerSummary> + Send + Sync,
    CM: CompareServicePort + Send + Sync,
    I: Instruments + Send + Sync,
{
    BatchService::<WiredBatchEnv<C, SS, MS, CM, I>>::new(
        cache,
        single_scheduler,
        multi_scheduler,
        compare,
        instruments,
    )
}
