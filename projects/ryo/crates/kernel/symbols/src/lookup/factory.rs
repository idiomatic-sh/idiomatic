//! Bind instruments once when constructing this component.
use super::{interface::LookupServicePort, service::LookupService};
use crate::probe::interface::ProbeServicePort;
use instrumentation::Instruments;
/// Construct this operation with the instruments and collaborators selected by the caller.
pub(crate) fn new<I>(
    kit: I,
    history: impl crate::history::interface::HistoryServicePort<Instruments = I>,
) -> impl LookupServicePort + ProbeServicePort
where
    I: Instruments,
{
    LookupService::new(kit, history)
}
