//! Bind closed project collection.
use super::interface::ProjectCollectServicePort;
use super::service::ProjectCollectService;
use crate::cross_file::concepts::project_writing::interface::ProjectWritingServicePort;
use crate::missing::interface::MissingServicePort;
use instrumentation::Instruments;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort as LanguagePort;
use ryo_relations::form::interface::FormServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use std::ops::Deref;

/// Bind language, contributor, dictionaries and selected writers.
pub fn new<L, M, I, D, W, Lang>(
    language: L,
    missing: M,
    instruments: I,
    dictionaries: D,
    writers: W,
    projector: impl FormServicePort + Send + Sync,
) -> impl ProjectCollectServicePort<Kit = I>
where
    L: Deref<Target = Lang> + Send + Sync,
    Lang: LanguagePort<Instruments = I>,
    M: MissingServicePort,
    D: InternServicePort<Instruments = I>,
    W: ProjectWritingServicePort<Kit = I>,
    I: Instruments,
{
    ProjectCollectService::new(
        language,
        missing,
        instruments,
        dictionaries,
        writers,
        projector,
    )
}
