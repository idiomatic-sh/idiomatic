//! Crate-visible factory constructing `EvalService` behind `EvalServicePort`.

use super::interface::EvalServicePort;
use super::service::{EvalEnv, EvalService};
use crate::domain::dsl::interface::DslServicePort;
use crate::domain::schedule::interface::ScheduleServicePort;
use crate::outbound::vm::interface::VmOutboundPort;
use instrumentation::Instruments;
use std::marker::PhantomData;

/// Domain collaborator pair bundling scheduler and query-DSL ports under two type parameters.
trait EvalDomain: Send + Sync {
    /// Pure LPT batch scheduler.
    type Schedule: ScheduleServicePort;
    /// Pure query-DSL evaluation service.
    type Dsl: DslServicePort;
}

/// Static domain collaborator pair witness.
struct WiredEvalDomain<S, D>(PhantomData<fn(S, D)>);

impl<S, D> EvalDomain for WiredEvalDomain<S, D>
where
    S: ScheduleServicePort,
    D: DslServicePort,
{
    type Schedule = S;
    type Dsl = D;
}

/// Collaborator pair bundling domain ports and outbound VM under two type parameters.
trait EvalDeps: Send + Sync {
    /// Pure LPT batch scheduler.
    type Schedule: ScheduleServicePort;
    /// Pure query-DSL evaluation service.
    type Dsl: DslServicePort;
    /// Outbound script evaluation VM.
    type Vm: VmOutboundPort;
}

/// Static collaborator pair witness.
struct WiredEvalDeps<D, V>(PhantomData<fn(D, V)>);

impl<D, V> EvalDeps for WiredEvalDeps<D, V>
where
    D: EvalDomain,
    V: VmOutboundPort,
{
    type Schedule = D::Schedule;
    type Dsl = D::Dsl;
    type Vm = V;
}

/// Static environment binding collaborator deps and instrumentation under two type parameters.
struct WiredEvalEnv<D, I>(PhantomData<fn(D, I)>);

impl<D, I> EvalEnv for WiredEvalEnv<D, I>
where
    D: EvalDeps,
    I: Instruments + Send + Sync,
{
    type Schedule = D::Schedule;
    type Dsl = D::Dsl;
    type Vm = D::Vm;
    type Instruments = I;
}

/// Construct an [`EvalServicePort`] from injected schedule, DSL, VM, and instrumentation ports.
pub(crate) fn new<S, D, V, I>(schedule: S, dsl: D, vm: V, instruments: I) -> impl EvalServicePort
where
    S: ScheduleServicePort,
    D: DslServicePort,
    V: VmOutboundPort,
    I: Instruments + Send + Sync,
{
    EvalService::<WiredEvalEnv<WiredEvalDeps<WiredEvalDomain<S, D>, V>, I>>::new(
        schedule,
        dsl,
        vm,
        instruments,
    )
}
