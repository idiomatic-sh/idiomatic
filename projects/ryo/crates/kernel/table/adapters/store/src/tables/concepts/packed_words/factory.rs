//! Bind packed words before opening the worker.
use super::interface::PackedWordsServicePort;
use super::service::PackedWordsService;
use instrumentation::Instruments;
/// Bind dependencies to choose a compact encoding for one immutable column.
pub(crate) fn new<I>(instruments: I) -> impl PackedWordsServicePort
where
    I: Instruments,
{
    PackedWordsService::new(instruments)
}
