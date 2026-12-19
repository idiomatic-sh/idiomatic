//! Bind the vocabulary projection for the worker.
use super::interface::ModelNamesServicePort;
use super::service::ModelNamesService;
use crate::domain::unresolved_names::interface::UnresolvedNamesServicePort;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;

/// Retain the worker's vocabulary and recorder across files.
pub(crate) fn new<I>(
    dictionaries: impl Dictionaries<Instruments = I>,
    unknowns: impl UnresolvedNamesServicePort + Clone + Send + Sync + 'static,
    instruments: I,
) -> impl ModelNamesServicePort + 'static
where
    I: Instruments,
{
    ModelNamesService::new(instruments, dictionaries, unknowns)
}
