//! Worker composition.
use super::interface::BoundWalkServicePort;
use super::service::BoundWalkService;
use instrumentation::Instruments;
/// Retain the worker constructor and provider selection.
pub fn new<I, W, C, R>(
    instruments: I,
    worker: W,
    constructors: C,
) -> impl BoundWalkServicePort<Roles = R, Constructors = C>
where
    I: Instruments,
    W: Fn(I) -> R,
    C: Copy,
{
    BoundWalkService::new(instruments, worker, constructors)
}
