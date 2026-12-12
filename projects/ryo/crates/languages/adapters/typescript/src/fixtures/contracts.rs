//! The contracts of the language over its own ports, for this provider's own unit tests.

use super::contract::QuietKit;
use crate::domain::fact_notes::interface::FactNotes as _;
use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::links::types::Linked;
use crate::inbound::use_cases::project::use_case::{ProjectContract, ProjectPorts};
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::factory::oxc_parser;
use crate::outbound::syntax::interface::SyntaxPort;
use ryo_language::project::interface::ProjectUseCase;

/// Builds the concrete `WalkUseCase` over TypeScript's real ports and quiet instruments.
#[must_use = "caller walks TypeScript files through this use case"]
pub(crate) fn walk() -> TypeScriptWalk<
    WalkPorts<impl SyntaxPort, crate::TypeScriptEmbeddedReaders, impl NotesPort, QuietKit>,
> {
    TypeScriptWalk {
        ports: WalkPorts {
            views: FileViewService.opener(QuietKit),
            syntax: oxc_parser(QuietKit),
            embedded: crate::TypeScriptEmbeddedReaders,
            notes: WalkNotes {
                facts: FactNotesService.extractor(QuietKit),
                codec: postcard(QuietKit),
            },
            instruments: QuietKit,
        },
    }
}

/// Builds the concrete `ProjectUseCase` with all four TypeScript manifest adapters.
#[must_use = "caller resolves TypeScript project manifests through this use case"]
pub(crate) fn project() -> impl ProjectUseCase<Derived = Linked> {
    ProjectContract::new(
        QuietKit,
        ProjectPorts {
            readers: crate::TypeScriptManifestReaders {
                instruments: QuietKit,
            },
            notes: postcard(QuietKit),
        },
    )
}
