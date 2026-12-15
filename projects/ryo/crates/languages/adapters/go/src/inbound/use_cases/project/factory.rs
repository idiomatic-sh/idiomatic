//! Bind the Go project reader to the collaborators chosen by the provider.

use super::use_case::ProjectUseCaseImpl;
use crate::domain::links::types::{LinkResolver, Linked};
use crate::domain::manifests::interface::ManifestsServicePort;
use crate::domain::modules::types::ModuleAssembler;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use ryo_language::project::interface::ProjectUseCase;

/// Construct the project reader with its manifest parser and notes codec.
pub(crate) fn new<I, F, C>(
    instruments: I,
    dependencies: ryo_language::ProjectDependencies<F, C>,
    manifests: impl ManifestsServicePort + Send + Sync,
    links: LinkResolver<I>,
    assembler: ModuleAssembler<I>,
    manifest: impl ManifestReadingOutboundPort,
    notes: impl NotesOutboundPort,
) -> impl ProjectUseCase<Derived = Linked, PerFile = ryo_language::NoPerFileProject>
where
    I: ryo_language::Instruments,
    F: ryo_language::FilesServicePort + Send + Sync,
    C: ryo_language::ProjectContextServicePort + Send + Sync,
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
