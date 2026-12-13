//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::conditions::service::ConditionsService;
use crate::domain::fields::service::FieldsService;
use crate::domain::file_view::types::RustWalk;
use crate::domain::links::service::LinksService;
use crate::domain::package_index::{
    interface::PackageIndex as _, service::PackageIndexService, types::PackageIndexBuilder,
};
use crate::domain::packages::service::PackagesService;
use crate::domain::paths::{interface::Paths as _, service::PathsService, types::ProjectSelector};
use crate::domain::syntax::constants::OPAQUE_MACROS;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::use_case::{ProjectContract, ProjectPorts};
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::conditions::factory::cargo_platform;
use crate::outbound::conditions::interface::ConditionsPort;
use crate::outbound::job_scheduling::factory::rayon as job_scheduler;
use crate::outbound::job_scheduling::interface::JobSchedulingPort;
use crate::outbound::manifest::factory::toml;
use crate::outbound::manifest::interface::ManifestPort;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::pattern_matching::factory::globset;
use crate::outbound::pattern_matching::interface::PatternMatchingPort;
use crate::outbound::repository::factory::native;
use crate::outbound::repository::interface::RepositoryPort;
use crate::outbound::syntax::factory::ra_ap_syntax;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::OpaqueMacros;
use ryo_language::ProjectContextService;
use ryo_language::{Instruments, RootPath};

/// Test project environment backed by real outbound adapters and `QuietKit`.
struct NativeProjectPorts<M, P, S, C, N> {
    /// Indexes retained repository files before linking.
    indexer: PackageIndexBuilder<QuietKit>,
    /// Decides which project phases the request requires.
    selector: ProjectSelector<QuietKit>,
    /// Reads packages once per workspace discovery round.
    package_reader: crate::CargoReader<QuietKit>,
    /// Repository path semantics.
    paths: PathsService,
    /// Project link analysis.
    links: LinksService,
    /// Package listing and identification.
    packages: PackagesService,
    /// Cargo platform batches.
    platforms: ConditionsService,
    /// Project receipt construction.
    context: ProjectContextService,
    /// Serial project link merger.
    merger: crate::CargoLinker<QuietKit>,
    /// Cargo manifest parser.
    manifest: M,
    /// Workspace glob matcher.
    matching: P,
    /// Parallel job scheduler.
    scheduler: S,
    /// Platform `cfg(...)` evaluator.
    conditions: C,
    /// Per-file note codec.
    notes: N,
    /// Quiet measuring kit.
    instruments: QuietKit,
}

impl<M, P, S, C, N> ProjectPorts for NativeProjectPorts<M, P, S, C, N>
where
    M: ManifestPort,
    P: PatternMatchingPort,
    S: JobSchedulingPort,
    C: ConditionsPort,
    N: NotesPort,
{
    type Manifest = M;
    type Matching = P;
    type Scheduler = S;
    type Conditions = C;
    type Notes = N;
    type Indexer = PackageIndexBuilder<QuietKit>;
    type Selector = ProjectSelector<QuietKit>;
    type PackageReader = crate::CargoReader<QuietKit>;
    type Merger = crate::CargoLinker<QuietKit>;
    type Kit = QuietKit;

    fn manifest(&self) -> &Self::Manifest {
        &self.manifest
    }

    fn open_repository(&self, root: &RootPath) -> impl RepositoryPort {
        native(self.instruments, root.clone())
    }

    fn matching(&self) -> &Self::Matching {
        &self.matching
    }

    fn scheduler(&self) -> &Self::Scheduler {
        &self.scheduler
    }

    fn conditions(&self) -> &Self::Conditions {
        &self.conditions
    }

    fn notes(&self) -> &Self::Notes {
        &self.notes
    }

    fn selector(&self) -> &Self::Selector {
        &self.selector
    }

    fn manifest_roles(&self) -> impl crate::domain::manifests::interface::Manifests {
        crate::domain::manifests::service::ManifestsService::new(
            self.instruments(),
            ryo_language::FilesService::new(self.instruments()),
        )
    }
    type Paths = PathsService;
    fn paths(&self) -> &Self::Paths {
        &self.paths
    }
    type Links = LinksService;
    fn links(&self) -> &Self::Links {
        &self.links
    }
    type Packages = PackagesService;
    fn packages(&self) -> &Self::Packages {
        &self.packages
    }
    type Platforms = ConditionsService;
    fn platforms(&self) -> &Self::Platforms {
        &self.platforms
    }
    type ProjectContext = ProjectContextService;
    fn context(&self) -> &Self::ProjectContext {
        &self.context
    }
    fn package_reader(&self) -> &Self::PackageReader {
        &self.package_reader
    }

    fn indexer(&self) -> &Self::Indexer {
        &self.indexer
    }

    fn merger(&self) -> &Self::Merger {
        &self.merger
    }

    fn instruments(&self) -> &Self::Kit {
        &self.instruments
    }
}

/// The `walk` use case over the language's real syntax and notes adapters.
#[must_use = "builds the concrete Rust walk for crate unit tests"]
pub(crate) fn walk() -> RustWalk<crate::RustWalkPorts<impl SyntaxPort, impl NotesPort, QuietKit>> {
    walk_with(QuietKit)
}

/// The production walk with a kit supplied by the unit test.
#[must_use = "builds the Rust walk with the caller's instruments"]
pub(crate) fn walk_with<I>(
    instruments: I,
) -> RustWalk<crate::RustWalkPorts<impl SyntaxPort, impl NotesPort, I>>
where
    I: Instruments,
{
    RustWalk {
        ports: WalkPorts {
            builders: ryo_language::BuildersService,
            expansion_marks: ryo_language::ExpansionMarksService,
            files: crate::domain::file_view::service::FileViewService,
            connection: ryo_language::ConnectionService,
            model: crate::domain::model::service::ModelService,
            fields: FieldsService::new(
                crate::domain::labels::service::LabelsService,
                instruments.clone(),
            ),
            mentions: crate::mentions(instruments.clone()),
            shapes: crate::rust_shapes(instruments.clone()),
            language: crate::domain::language::service::LanguageService::new(instruments.clone()),
            syntax: ra_ap_syntax(OpaqueMacros(&OPAQUE_MACROS), instruments.clone()),
            notes: WalkNotes {
                facts: crate::note_extractor(instruments.clone()),
                codec: postcard(instruments.clone()),
            },
            instruments,
        },
    }
}

/// The `project` use case over the language's real outbound adapters.
#[must_use = "builds the concrete Rust project reader for crate unit tests"]
pub(crate) fn project() -> ProjectContract<impl ProjectPorts> {
    ProjectContract::new(NativeProjectPorts {
        indexer: PackageIndexService.builder(QuietKit),
        selector: PathsService.selector(QuietKit),
        paths: PathsService,
        links: LinksService,
        packages: PackagesService,
        platforms: ConditionsService,
        context: ProjectContextService,
        package_reader: crate::package_reader(QuietKit),
        merger: crate::link_merger(QuietKit),
        manifest: toml(QuietKit),
        matching: globset(QuietKit),
        scheduler: job_scheduler(QuietKit),
        conditions: cargo_platform(QuietKit),
        notes: postcard(QuietKit),
        instruments: QuietKit,
    })
}
