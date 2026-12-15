//! Construct a worker from the caller's selected dependencies.
use crate::worker::interface::WorkerServicePort;

/// A plan codec only needs the recorder. Syntax execution requires a tree lookup too.
///
/// ```compile_fail,E0277
/// use ryo_operators::worker::interface::WorkerServicePort as _;
/// let _ = ryo_operators::factory::new((instrumentation::Off,)).prefix();
/// ```
#[must_use = "select the worker operation"]
pub fn new<D>(inputs: D) -> impl WorkerServicePort<D> {
    crate::worker::factory::new(inputs)
}
