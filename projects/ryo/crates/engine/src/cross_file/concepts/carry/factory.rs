//! Construct the component behind its contract.
use super::{interface::CarryServicePort, service::CarryService};
use instrumentation::Instruments;
/// Bind the selected collaborators for cross-file evaluation.
pub(crate) fn new<I, D>(instruments: I, dictionaries: D) -> impl CarryServicePort<D>
where
    I: Instruments,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
{
    CarryService::new(instruments, dictionaries)
}
