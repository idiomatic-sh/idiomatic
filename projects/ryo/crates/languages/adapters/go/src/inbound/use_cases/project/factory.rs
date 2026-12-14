//! Bind the Go project reader to the collaborators chosen by the provider.

use super::use_case::ProjectUseCaseImpl;
use crate::domain::links::types::{LinkResolver, Linked};
use crate::domain::manifests::interface::Manifests;
use crate::domain::modules::types::ModuleAssembler;
use crate::outbound::manifest_reading::interface::ManifestReadingPort;
use crate::outbound::notes::interface::NotesPort;
use ryo_language::project::interface::ProjectUseCase;

/// Construct the project reader with its manifest parser and notes codec.
pub(crate) fn new<I>(
    instruments: I,
    files: impl ryo_language::Files + Send + Sync,
    manifests: impl Manifests + Send + Sync,
    links: LinkResolver<I>,
    assembler: ModuleAssembler<I>,
    manifest: impl ManifestReadingPort,
    notes: impl NotesPort,
) -> impl ProjectUseCase<Derived = Linked, PerFile = ryo_language::NoPerFileProject>
where
    I: ryo_language::Instruments,
{
    ProjectUseCaseImpl::new(
        instruments,
        files,
        manifests,
        links,
        assembler,
        manifest,
        notes,
    )
}
