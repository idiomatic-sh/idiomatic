//! Bind the Go project reader to the collaborators chosen by the provider.

use super::use_case::ProjectUseCaseImpl;
use crate::domain::links::interface::LinksServicePort;
use crate::domain::links::types::Linked;
use crate::domain::manifests::interface::ManifestsServicePort;
use crate::domain::modules::interface::ModulesServicePort;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use ryo_language::Instruments;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::project::concepts::provider::interface::ProviderServicePort;
use ryo_language::project::concepts::provider::types::NoPerFileReader as NoPerFileProject;
/// Construct the project reader with its manifest parser and notes codec.
pub(crate) fn new<I, F, C>(
    instruments: I,
    dependencies: ProjectDependencies<F, C>,
    manifests: impl ManifestsServicePort + Send + Sync,
    links: impl LinksServicePort,
    assembler: impl ModulesServicePort,
    manifest: impl ManifestReadingOutboundPort,
    notes: impl NotesOutboundPort,
) -> impl ProviderServicePort<Derived = Linked, PerFile = NoPerFileProject>
where
    I: Instruments,
    F: FilesServicePort + Send + Sync,
    C: ProjectContextServicePort + Send + Sync,
{
    ProjectUseCaseImpl::new(
        instruments,
        dependencies,
        manifests,
        links,
        assembler,
        manifest,
        notes,
    )
}
