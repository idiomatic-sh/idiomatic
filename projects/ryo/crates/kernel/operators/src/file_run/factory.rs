//! Select the worker's measured file sessions at composition.
use super::interface::FileRunServicePort;
use super::service::FileRunService;
use instrumentation::Instruments;

/// Retain the worker observer for each demand and each restricted loan.
pub fn new<I>(instruments: I) -> impl FileRunServicePort<Kit = I>
where
    I: Instruments,
{
    FileRunService::new(instruments)
}
