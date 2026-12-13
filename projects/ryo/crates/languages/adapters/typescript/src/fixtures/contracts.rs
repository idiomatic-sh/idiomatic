//! The contracts of the language over its own ports, for this provider's own unit tests.

use super::contract::QuietKit;
use crate::domain::catalogs::{interface::Catalogs as _, service::CatalogsService};
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::links::types::Linked;
use crate::domain::links::{interface::Links as _, service::LinksService};
use crate::domain::packages::{interface::Packages as _, service::PackagesService};
use crate::inbound::use_cases::project::use_case::{ProjectContract, ProjectPorts};
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxPort;
use ryo_language::project::interface::ProjectUseCase;

/// Builds the concrete `WalkUseCase` over TypeScript's real ports and quiet instruments.
#[must_use = "caller walks TypeScript files through this use case"]
pub(crate) fn walk() -> TypeScriptWalk<
    WalkPorts<
        impl SyntaxPort<QuietKit>,
        impl crate::inbound::use_cases::walk::use_case::EmbeddedReaders,
        impl NotesPort,
        QuietKit,
    >,
> {
    crate::build_walk(QuietKit)
}

/// Builds the concrete `ProjectUseCase` with all four TypeScript manifest adapters.
#[must_use = "caller resolves TypeScript project manifests through this use case"]
pub(crate) fn project() -> impl ProjectUseCase<Derived = Linked> {
    ProjectContract::new(
        QuietKit,
        ProjectPorts {
            manifests: crate::domain::manifests::service::ManifestsService::new(QuietKit),
            packages: PackagesService.assembler(QuietKit),
            catalogs: CatalogsService.resolver(QuietKit),
            links: LinksService.resolver(QuietKit),
            readers: crate::TypeScriptManifestReaders {
                instruments: QuietKit,
            },
            notes: postcard(QuietKit),
        },
    )
}
