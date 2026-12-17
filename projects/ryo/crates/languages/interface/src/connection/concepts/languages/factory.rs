//! Bind language registrations and the vocabulary exporter.
use super::interface::LanguagesServicePort;
use super::service::LanguagesService;
use super::types::Languages;
use crate::connection::concepts::language_connection::interface::WalkEngineServicePort;
use crate::connection::concepts::project_engine::interface::ProjectEngineServicePort;
use crate::connection::concepts::vocabulary::interface::VocabularyServicePort;
use instrumentation::Instruments;

/// Retain the registered languages and selected vocabulary policy.
pub fn new<
    W: WalkEngineServicePort,
    P: ProjectEngineServicePort,
    V: VocabularyServicePort + Send + Sync,
    I: Instruments,
>(
    languages: Languages<W, P>,
    export: V,
    instruments: I,
) -> impl LanguagesServicePort<Walk = W, Project = P> {
    LanguagesService::new(languages, export, instruments)
}
