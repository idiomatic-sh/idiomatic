//! Construct the component behind its contract.
use super::interface::WalkedValuesServicePort;
use super::service::WalkedValuesService;
use crate::domain::file_view::interface::FileViewServicePort;
use ryo_language::Instruments;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;

/// Bind the worker's inputs for all files.
pub(crate) fn new<I, V, D>(instruments: I, view: V, decoded: D) -> impl WalkedValuesServicePort<I>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    D: Decoded + Clone + Send + Sync + 'static,
{
    WalkedValuesService::new(instruments, view, decoded)
}
