//! Link or register this provider with caller-supplied dependencies.

use crate::domain::pieces::interface::Pieces as _;

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::go_names::interface::StringTokenServicePort;
use crate::domain::links::{interface::Links as _, service::LinksService};
use crate::domain::modules::{interface::Modules as _, service::ModulesService};
use crate::domain::roles::{interface::Roles as _, service::RolesService};
use crate::inbound::use_cases::project::use_case::{ProjectContract, ProjectPorts};
use crate::inbound::use_cases::walk;
use crate::inbound::use_cases::walk::readers::fills::{
    self,
    interface::{Readers, RelationReadersServicePort},
};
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

/// Bind the parser and the string token reader for each worker.
pub(crate) fn build_walk<I, L, N, G>(
    instruments: I,
    language: impl Fn(I) -> L + Send + Sync + 'static,
    names: impl Fn() -> N + Clone + Send + Sync + 'static,
    tokens: impl Fn() -> G + Clone + Send + Sync + 'static,
) -> impl ryo_language::WalkFactoryServicePort<
    Worker: ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>,
>
where
    I: Instruments,
    L: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    G: StringTokenServicePort + Send + Sync + 'static,
    N: crate::domain::go_names::interface::GoNames + Send + Sync + 'static,
{
    move || {
        build_worker(
            instruments.clone(),
            language(instruments.clone()),
            tokens.clone(),
            names.clone(),
        )
    }
}

/// Builds the concrete Go walk wired with its parser, notes codec, and measuring kit.
fn build_worker<I, G, N>(
    instruments: I,
    language: impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    tokens: impl Fn() -> G,
    names: impl Fn() -> N,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>
where
    I: Instruments,
    G: StringTokenServicePort + Send + Sync + 'static,
    N: crate::domain::go_names::interface::GoNames + Send + Sync + 'static,
{
    let readers = relation_readers(&instruments, &tokens, names);
    let roles = RolesService;
    walk::factory::new(WalkPorts {
        fields: roles.classifier(instruments.clone()),
        roles,
        language,
        modfile: crate::domain::modfile::service::ModfileService::new(instruments.clone()),
        views: FileViewService.opener(instruments.clone()),
        syntax: crate::outbound::syntax::adapters::tree_sitter_go::factory::new(
            instruments.clone(),
            ryo_language::SourceTextService::owned(instruments.clone()),
            crate::domain::tree_shapes::service::TreeShapesService::new(instruments.clone()),
            crate::domain::pieces::service::PiecesService.arranger(instruments.clone()),
        ),
        fills: fills::factory::new(instruments.clone(), readers),
        notes: WalkNotes {
            facts: crate::domain::fact_notes::factory::new(tokens(), instruments.clone()),
            codec: postcard(instruments.clone()),
        },
        instruments,
    })
}

/// Select the catalog readers once for this worker.
pub(crate) fn relation_readers<I, G, N, T, A>(
    instruments: &I,
    tokens: &T,
    names: A,
) -> impl RelationReadersServicePort<I> + use<I, G, N, T, A>
where
    I: Instruments,
    T: Fn() -> G,
    A: Fn() -> N,
    G: StringTokenServicePort + Send + Sync + 'static,
    N: crate::domain::go_names::interface::GoNames + Send + Sync + 'static,
{
    use crate::domain::relations::collections::relations;
    let definitions = || {
        crate::domain::definitions::factory::new(
            instruments.clone(),
            names(),
            tokens(),
            crate::domain::assignments::factory::new(instruments.clone(), tokens()),
        )
    };
    let name_writer = || {
        crate::domain::go_names::factory::new(
            instruments.clone(),
            names(),
            tokens(),
            crate::domain::literals::factory::new(
                instruments.clone(),
                crate::domain::literals::service::LiteralsService,
            ),
        )
    };
    Readers {
        annotates: relations::annotates::factory::new(instruments.clone(), definitions()),
        assigns: relations::assigns::factory::new(instruments.clone(), definitions()),
        call_argument: relations::call_argument::factory::new(instruments.clone(), name_writer()),
        comment: relations::comment::factory::new(instruments.clone(), names()),
        defines: relations::defines::factory::new(instruments.clone(), definitions()),
        directive: relations::directive::factory::new(instruments.clone()),
        entry: relations::entry::factory::new(instruments.clone(), names()),
        function: relations::function::factory::new(
            instruments.clone(),
            crate::domain::signatures::factory::new(instruments.clone(), names()),
        ),
        inherits: relations::inherits::factory::new(instruments.clone(), names()),
        mapping: relations::mapping::factory::new(instruments.clone()),
        parameter: relations::parameter::factory::new(
            instruments.clone(),
            crate::domain::signatures::factory::new(instruments.clone(), names()),
        ),
        reference: relations::reference::factory::new(
            instruments.clone(),
            crate::domain::slots::factory::new(instruments.clone(), names()),
        ),
        resolves: relations::resolves::factory::new(
            instruments.clone(),
            crate::domain::specs::factory::new(instruments.clone(), names()),
        ),
        scope: relations::scope::factory::new(instruments.clone()),
        source_location: relations::source_location::factory::new(instruments.clone()),
        static_call: relations::static_call::factory::new(instruments.clone(), name_writer()),
        static_import: relations::static_import::factory::new(instruments.clone(), name_writer()),
        string_literal: relations::string_literal::factory::new(instruments.clone(), name_writer()),
        syntax_error: relations::syntax_error::factory::new(instruments.clone()),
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
