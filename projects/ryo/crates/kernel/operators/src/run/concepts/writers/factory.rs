//! Choose lazy worker output and its recording scope.
use super::interface::WritersServicePort;
use super::service::WritersService;
use instrumentation::Instruments;

/// Defer opening storage until the first emitted row, column or nonempty batch.
pub fn new(instruments: impl Instruments) -> impl WritersServicePort + Clone + Send + Sync {
    WritersService::new(instruments)
}
