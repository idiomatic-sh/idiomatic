//! Construct the component behind its contract.
use super::interface::WalkedModelServicePort;
use super::service::WalkedModelService;
use crate::domain::file_view::interface::FileViewServicePort;
use ryo_language::Instruments;

/// Bind the worker's recorder and selected dependencies.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I>,
) -> impl WalkedModelServicePort<I>
where
    I: Instruments,
{
    WalkedModelService::new(instruments, view)
}
