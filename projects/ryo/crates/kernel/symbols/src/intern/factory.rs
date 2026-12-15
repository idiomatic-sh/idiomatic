//! Bind dictionary setup, snapshot publication and live reads.
use super::{interface::InternServicePort, service::InternService};
use crate::probe::interface::ProbeServicePort;
use crate::{history::interface::HistoryServicePort, lookup::interface::LookupServicePort};
use instrumentation::Instruments;
/// Construct this operation with the instruments and collaborators selected by the caller.
pub(crate) fn new<I>(
    kit: I,
    history: impl HistoryServicePort<Instruments = I>,
    lookup: impl LookupServicePort + ProbeServicePort,
) -> impl InternServicePort<Instruments = I>
where
    I: Instruments,
{
    InternService::new(kit, history, lookup)
}
