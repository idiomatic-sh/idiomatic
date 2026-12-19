//! Choose the candidate cursor used on each validated scan.
use super::interface::CandidateCursorServicePort;
use super::service::CandidateCursorService;
use instrumentation::Instruments;

/// Bind the worker recorder before the first scan opens.
pub fn new<I>(kit: I) -> impl CandidateCursorServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    CandidateCursorService::new(kit)
}
