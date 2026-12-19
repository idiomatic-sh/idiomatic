//! Construct the component behind its contract.
use super::interface::CarryServicePort;
use super::service::CarryService;
use crate::cross_file::concepts::packing::interface::PackingServicePort;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;

/// Bind the selected collaborators for cross-file evaluation.
pub fn new<I, D>(
    instruments: I,
    dictionaries: D,
    packing: impl PackingServicePort,
) -> impl CarryServicePort<D>
where
    I: Instruments,
    D: InternServicePort<Instruments = I>,
{
    CarryService::new(instruments, dictionaries, packing)
}
