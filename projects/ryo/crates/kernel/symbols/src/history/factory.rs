//! Bind instruments once when constructing this component.
use super::{interface::HistoryServicePort, service::HistoryService};
use instrumentation::Instruments;
/// Construct this operation with the instruments and collaborators selected by the caller.
pub(crate) fn new<I>(kit: I) -> impl HistoryServicePort<Instruments = I>
where
    I: Instruments,
{
    HistoryService::new(kit)
}
