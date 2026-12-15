//! Construct the HTML relation writers behind their contract.
use super::interface::WalkedValuesServicePort;
use super::service::WalkedValuesService;
use crate::domain::file_view::interface::FileViewServicePort;
use ryo_language::Instruments;

/// Share one choice of file view and recorder across the worker's relation writers.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<I> + Clone + Send + Sync + 'static,
) -> impl WalkedValuesServicePort<I> + Clone + Send + Sync + 'static
where
    I: Instruments,
{
    WalkedValuesService::new(instruments, view)
}
