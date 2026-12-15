//! Construct the component behind its contract.
use super::interface::WalkedProseServicePort;
use super::service::WalkedProseService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::inline_prose::interface::InlineProseServicePort;
use crate::domain::labels::interface::LabelsServicePort;
use crate::domain::walked_model::interface::WalkedModelServicePort;
use ryo_language::Instruments;

/// Bind the worker's recorder and selected dependencies.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I>,
    model: impl WalkedModelServicePort<I>,
    inline: impl InlineProseServicePort<I>,
    labels: impl LabelsServicePort,
) -> impl WalkedProseServicePort<I>
where
    I: Instruments,
{
    WalkedProseService::new(instruments, view, model, inline, labels)
}
