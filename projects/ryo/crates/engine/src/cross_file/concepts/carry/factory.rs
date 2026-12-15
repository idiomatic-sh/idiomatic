//! Construct the component behind its contract.
use super::interface::CarryServicePort;
use super::service::CarryService;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;

/// Bind the selected collaborators for cross-file evaluation.
pub(crate) fn new<I, D>(instruments: I, dictionaries: D) -> impl CarryServicePort<D>
where
    I: Instruments,
    D: InternServicePort<Instruments = I>,
{
    CarryService::new(instruments, dictionaries)
}
