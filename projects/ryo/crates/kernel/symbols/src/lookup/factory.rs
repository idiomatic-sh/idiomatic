//! Bind instruments once when constructing this component.
use super::interface::LookupServicePort;
use super::service::LookupService;
use crate::history::interface::HistoryServicePort;
use crate::probe::interface::ProbeServicePort;
use instrumentation::Instruments;
/// Construct this operation with the instruments and collaborators selected by the caller.
pub fn new<I, H>(kit: I, history: H) -> impl LookupServicePort + ProbeServicePort<History = H>
where
    I: Instruments,
    H: HistoryServicePort,
{
    LookupService::new(kit, history)
}
