//! Link or register this provider with caller-supplied dependencies.

use crate::domain::pieces::interface::Pieces as _;

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoWalk;
use crate::domain::go_names::interface::StringTokenServicePort;
use crate::domain::links::{interface::Links as _, service::LinksService};
use crate::domain::modules::{interface::Modules as _, service::ModulesService};
use crate::domain::roles::{interface::Roles as _, service::RolesService};
use crate::inbound::use_cases::project::use_case::{ProjectContract, ProjectPorts};
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::manifest_reading::factory::gomod;
use crate::outbound::manifest_reading::interface::ManifestReadingPort;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesPort;
use ryo_language::Instruments;

/// Production project environment wiring Go's manifest reader and notes codec.
#[derive(Debug)]
struct GoProjectPorts<M, N> {
    /// Go manifest parser (`go.mod` / `go.work`).
    manifest: M,
    /// Per-file note codec (`postcard`).
    notes: N,
}

impl<M, N> ProjectPorts for GoProjectPorts<M, N>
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

/// Bind the parser and the import-note token reader for each worker.
pub(crate) fn build_walk<I, L, G>(
    instruments: I,
    language: impl Fn(I) -> L + Send + Sync + 'static,
    import_tokens: impl Fn() -> G + Send + Sync + 'static,
) -> impl ryo_language::WalkFactoryServicePort<
    Worker: ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>,
>
where
    I: Instruments,
    L: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    G: StringTokenServicePort + Send + Sync + 'static,
{
    move || {
        build_worker(
            instruments.clone(),
            language(instruments.clone()),
            import_tokens(),
        )
    }
}

/// Builds the concrete Go walk wired with its parser, notes codec, and measuring kit.
fn build_worker<I>(
    instruments: I,
    language: impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    import_tokens: impl StringTokenServicePort + Send + Sync + 'static,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>
where
    I: Instruments,
{
    GoWalk {
        ports: WalkPorts {
            fields: RolesService.classifier(instruments.clone()),
            language,
            modfile: crate::domain::modfile::service::ModfileService::new(instruments.clone()),
            views: FileViewService.opener(instruments.clone()),
            syntax: crate::outbound::syntax::adapters::tree_sitter_go::factory::new(
                instruments.clone(),
                ryo_language::SourceTextService::owned(instruments.clone()),
                crate::domain::tree_shapes::service::TreeShapesService::new(instruments.clone()),
                crate::domain::pieces::service::PiecesService.arranger(instruments.clone()),
            ),
            notes: WalkNotes {
                facts: crate::domain::fact_notes::factory::new(import_tokens, instruments.clone()),
                codec: postcard(instruments.clone()),
            },
            instruments,
        },
    }
}

/// Builds the concrete Go project reader wired with its manifest reader and notes codec.
pub(crate) fn build_project<I>(
    instruments: I,
    files: impl ryo_language::Files + Send + Sync + 'static,
) -> ProjectContract<impl ProjectPorts, I, impl ryo_language::Files + Send + Sync>
where
    I: Instruments,
{
    ProjectContract::new(
        instruments.clone(),
        files,
        crate::domain::manifests::service::ManifestsService::new(instruments.clone()),
        LinksService.resolver(instruments.clone()),
        ModulesService.assembler(instruments.clone()),
        GoProjectPorts {
            manifest: gomod(instruments.clone()),
            notes: postcard(instruments),
        },
    )
}

/// Registers Go's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if Go's fixed vocabulary contains an empty or duplicate entry.
pub fn new<I, D, R>(
    instruments: I,
    dependencies: D,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, ryo_language::FixedNamesError>
where
    I: Instruments,
    D: ryo_language::Files + Send + Sync + 'static,
    R: ryo_language::LanguageRegistration<I>,
{
    let walk = build_walk(
        instruments.clone(),
        crate::domain::language::factory::new,
        || crate::domain::go_names::service::GoNamesService,
    );
    let project = build_project(instruments.clone(), dependencies);
    ryo_language::link!(
        crate::domain::language::constants::NAME,
        walk: walk,
        project: project,
        manifests: crate::inbound::use_cases::project::use_case::GoManifests,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}
