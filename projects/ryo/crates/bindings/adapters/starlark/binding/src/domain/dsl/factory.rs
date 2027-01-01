//! Crate-visible factory constructing `DslService` behind `DslServicePort`.

use super::interface::DslServicePort;
use super::service::DslService;
use instrumentation::Instruments;

/// Construct a measured [`DslServicePort`] bound to `instruments`.
pub(crate) const fn new<I>(instruments: I) -> impl DslServicePort + Clone
where
    I: Instruments + Send + Sync,
{
    DslService::new(instruments)
}
