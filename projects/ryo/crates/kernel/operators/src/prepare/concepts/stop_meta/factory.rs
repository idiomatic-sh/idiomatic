//! Precompute stop conditions for the selected execution plan.
use super::interface::StopMetaServicePort;
use super::service::StopMetaService;
use instrumentation::Instruments;

/// Precompute stop conditions for the selected execution plan.
pub fn new<I>(instruments: I) -> impl StopMetaServicePort
where
    I: Instruments,
{
    StopMetaService::new(instruments)
}
