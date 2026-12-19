//! Choose lazy worker output and its recording scope.
use super::interface::WritersServicePort;
use super::service::WritersService;
use instrumentation::Instruments;

/// Defer opening storage until the first emitted row, column or nonempty batch.
pub fn new<I>(instruments: I) -> impl WritersServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    WritersService::new(instruments)
}
