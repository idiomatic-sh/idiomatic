//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoWalk;
use crate::domain::links::{interface::Links as _, service::LinksService};
use crate::domain::modules::{interface::Modules as _, service::ModulesService};
use crate::domain::pieces::interface::Pieces as _;
use crate::domain::roles::{interface::Roles as _, service::RolesService};
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::use_case::{ProjectContract, ProjectPorts};
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::manifest_reading::factory::gomod;
use crate::outbound::manifest_reading::interface::ManifestReadingPort;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::factory::tree_sitter_go;
use crate::outbound::syntax::interface::SyntaxPort;

/// Test project environment backed by real outbound adapters.
struct NativeProjectPorts<M, N> {
    /// Go manifest parser (`go.mod` / `go.work`).
    manifest: M,
    /// Per-file note codec (`postcard`).
    notes: N,
}

impl<M, N> ProjectPorts for NativeProjectPorts<M, N>
where
    M: ManifestReadingPort,
    N: NotesPort,
{
    type Manifest = M;
    type Notes = N;

    fn manifest(&self) -> &Self::Manifest {
        &self.manifest
    }

    fn notes(&self) -> &Self::Notes {
        &self.notes
    }
}

/// The `walk` use case over the language's real syntax and notes adapters.
#[must_use = "builds the concrete Go walk for crate unit tests"]
pub(crate) fn walk() -> GoWalk<WalkPorts<impl SyntaxPort, impl NotesPort, QuietKit>> {
    GoWalk {
        ports: WalkPorts {
            fields: RolesService.classifier(QuietKit),
            language: crate::domain::language::service::LanguageService::new(QuietKit),
            modfile: crate::domain::modfile::service::ModfileService::new(QuietKit),
            views: FileViewService.opener(QuietKit),
            syntax: tree_sitter_go(
                QuietKit,
                ryo_language::SourceTextService::owned(QuietKit),
                crate::domain::tree_shapes::service::TreeShapesService::new(QuietKit),
                crate::domain::pieces::service::PiecesService.arranger(QuietKit),
            ),
            notes: WalkNotes {
                facts: FactNotesService::new(QuietKit),
                codec: postcard(QuietKit),
            },
            instruments: QuietKit,
        },
    }
}

/// The `project` use case over the language's real outbound adapters.
#[must_use = "builds the concrete Go project reader for crate unit tests"]
pub(crate) fn project() -> ProjectContract<impl ProjectPorts, QuietKit> {
    ProjectContract::new(
        QuietKit,
        crate::domain::manifests::service::ManifestsService::new(QuietKit),
        LinksService.resolver(QuietKit),
        ModulesService.assembler(QuietKit),
        NativeProjectPorts {
            manifest: gomod(QuietKit),
            notes: postcard(QuietKit),
        },
    )
}
