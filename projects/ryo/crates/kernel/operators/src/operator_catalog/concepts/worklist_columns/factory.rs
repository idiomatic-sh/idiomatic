//! Select field binding before opening a worklist.
use super::interface::WorklistColumnsServicePort;
use super::service::WorklistColumnsService;
use instrumentation::Instruments;

/// Keep the supplied observer for each borrowed session.
pub fn new<I>(kit: I) -> impl WorklistColumnsServicePort
where
    I: Instruments,
{
    WorklistColumnsService::new(kit)
}
