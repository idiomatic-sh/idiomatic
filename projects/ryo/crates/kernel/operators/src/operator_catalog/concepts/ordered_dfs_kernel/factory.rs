//! Configure ordered traversal before opening any file or table.
use super::interface::OrderedDfsKernelServicePort;
use super::service::OrderedDfsKernelService;
use instrumentation::Instruments;

/// Retain the observer that measures the item and each ordered traversal.
pub fn new<I>(instruments: I) -> impl OrderedDfsKernelServicePort<Kit = I>
where
    I: Instruments,
{
    OrderedDfsKernelService::new(instruments)
}
