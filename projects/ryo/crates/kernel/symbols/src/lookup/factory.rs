//! Bind instruments once when constructing this component.
use super::interface::LookupServicePort;
use super::service::LookupService;
use crate::history::interface::HistoryServicePort;
use crate::probe::interface::ProbeServicePort;
use instrumentation::Instruments;
/// Construct this operation with the instruments and collaborators selected by the caller.
pub(crate) fn new<I>(
    kit: I,
    history: impl HistoryServicePort<Instruments = I>,
) -> impl LookupServicePort + ProbeServicePort
where
    I: Instruments,
{
    LookupService::new(kit, history)
}
