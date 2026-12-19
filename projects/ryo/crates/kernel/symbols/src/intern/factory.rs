//! Bind dictionary setup, snapshot publication and live reads.
use super::{interface::InternServicePort, service::InternService};
use crate::lookup::interface::LookupServicePort;
use crate::probe::interface::ProbeServicePort;
use instrumentation::Instruments;
/// Construct this operation with the instruments and collaborators selected by the caller.
pub(crate) fn new<I>(
    kit: I,
    lookup: impl LookupServicePort + ProbeServicePort,
) -> impl InternServicePort<Instruments = I>
where
    I: Instruments,
{
    InternService::new(kit, lookup)
}
