//! Construct the component behind its contract.
use super::interface::WorkerServicePort;
/// Bind only the inputs supplied by the caller.
pub(crate) fn new<D>(inputs: D) -> impl WorkerServicePort<D> {
    super::service::WorkerService::new(inputs)
}
