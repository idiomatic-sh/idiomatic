//! Syntax and project policies selected by the Python provider root.
use crate::domain;
use crate::domain::language::constants::PYTHON_MANIFESTS;
use crate::domain::model_names::interface::ModelNames;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::node::service::NodeService;
use crate::domain::node::types::RowProjection;
use crate::domain::packages::types::MetadataDemand;
use crate::domain::standard_library::service::StandardLibraryService;
use crate::inbound::use_cases::project::service::{ProjectPorts, ReaderFactory};
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::outbound::manifest_reading::factory::{pep621, pip, pipenv, poetry, uv};
use crate::outbound::manifest_reading::interface::ManifestReadingPort as _;
use crate::outbound::manifest_reading::types::{AvailableManifests, Claim, ManifestRead};

use crate::outbound::notes::factory::postcard;
use crate::types::{PythonSemantics, SemanticProvider};
use crate::{Unresolved, language, outbound, unresolved};
use domain::links::service::LinksService;
use ryo_language::Instruments;
use ryo_language::{ManifestFile, ManifestName};

/// Token traversal and row projection for the selected vocabulary.
type Layout<I, W> = domain::layout_facts::service::LayoutFactsService<
    I,
    NodeService,
    domain::token_links::service::TokenLinksService<I, NodeService, W>,
>;

/// Named indentation projection over the same physical layout policy.
type Indentation<I, W> = domain::indent_region::service::IndentRegionService<
    I,
    Layout<I, W>,
    NodeService,
    ryo_language::CellsService,
>;

/// Syntax and vocabulary for all row writers in a linked walk.
fn projection<W>(names: W) -> RowProjection<NodeService, W> {
    RowProjection {
        nodes: NodeService,
        names,
    }
}

/// Select physical token traversal and pairing together.
pub(crate) fn layout_facts<I, W>(names: W, instruments: I) -> Layout<I, W>
where
    I: Instruments,
    W: ModelNames,
{
    domain::layout_facts::service::LayoutFactsService::new(
        NodeService,
        domain::token_links::service::TokenLinksService::new(
            projection(names),
            instruments.clone(),
        ),
        instruments,
    )
}

/// Select the layout scanner used for named indentation rows.
pub(crate) fn indent_region<I, W>(names: W, instruments: I) -> Indentation<I, W>
where
    I: Instruments,
    W: ModelNames,
{
    domain::indent_region::service::IndentRegionService::new(
        layout_facts(names, instruments.clone()),
        NodeService,
        ryo_language::CellsService,
        instruments,
    )
}

/// Bind decoded percent-format projection and grammar flags.
pub(crate) fn format_syntax<I, W>(
    names: W,
    instruments: I,
) -> domain::format_syntax::service::FormatSyntaxService<I, NodeService, W>
where
    I: Instruments,
    W: ModelNames,
{
    domain::format_syntax::service::FormatSyntaxService::new(projection(names), instruments)
}

/// Bind the literal expression projection.
pub(crate) fn literal_expression_parsing<I, W>(
    names: W,
    instruments: I,
) -> domain::literal_expression_parsing::service::LiteralExpressionParsingService<I, NodeService, W>
where
    I: Instruments,
    W: ModelNames,
{
    domain::literal_expression_parsing::service::LiteralExpressionParsingService::new(
        projection(names),
        instruments,
    )
}

/// Bind annotation classification and projection.
pub(crate) fn semantic_syntax<I, W>(
    names: W,
    instruments: I,
) -> domain::semantic_syntax::service::SemanticSyntaxService<I, NodeService, W>
where
    I: Instruments,
    W: ModelNames,
{
    domain::semantic_syntax::service::SemanticSyntaxService::new(projection(names), instruments)
}

/// Bind name facts to the provider kit.
pub(crate) fn name_facts<I>(instruments: I) -> <PythonSemantics as SemanticProvider<I>>::NameFacts
where
    I: Instruments,
{
    NameFactsService::new(NodeService, instruments)
}

/// Bind standard library to the provider kit.
pub(crate) fn standard<I>(
    instruments: I,
) -> <PythonSemantics as SemanticProvider<I>>::StandardLibrary
where
    I: Instruments,
{
    StandardLibraryService::new(NodeService, name_facts(instruments.clone()), instruments)
}

/// Factory building the five Python manifest readers for each project request.
#[derive(Clone, Debug)]
struct PythonReaderFactory<I, P, D> {
    /// Package grammar shared across manifest formats.
    packages: P,
    /// Version and checkout policy.
    dependencies: D,
    /// Measuring kit supplied by the linked provider.
    instruments: I,
}

impl<
    I: Instruments,
    P: domain::packages::interface::Packages + Clone + Send + Sync,
    D: domain::dependencies::interface::Dependencies + Clone + Send + Sync,
> ReaderFactory for PythonReaderFactory<I, P, D>
{
    fn manifests(&self) -> &'static [ManifestName] {
        PYTHON_MANIFESTS
    }

    fn read_all(
        &self,
        available: &[ManifestFile],
        demand_of: &mut impl FnMut(&ManifestFile) -> Option<MetadataDemand>,
        on_reading: &mut impl FnMut(&ManifestFile, ManifestRead),
    ) {
        let pep621_reader = pep621(
            self.packages.clone(),
            self.dependencies.clone(),
            self.instruments.clone(),
        );
        let uv_reader = uv(self.packages.clone(), self.instruments.clone());
        let poetry_reader = poetry(
            self.packages.clone(),
            self.dependencies.clone(),
            self.instruments.clone(),
        );
        let pip_reader = pip(
            self.packages.clone(),
            self.dependencies.clone(),
            self.instruments.clone(),
            AvailableManifests(available.to_vec()),
        );
        let pipenv_reader = pipenv(
            self.packages.clone(),
            self.dependencies.clone(),
            self.instruments.clone(),
        );
        for manifest in available {
            let Some(demand) = demand_of(manifest) else {
                continue;
            };
            if pep621_reader.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, pep621_reader.read(manifest, demand));
            }
            if uv_reader.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, uv_reader.read(manifest, demand));
            }
            if poetry_reader.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, poetry_reader.read(manifest, demand));
            }
            if pip_reader.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, pip_reader.read(manifest, demand));
            }
            if pipenv_reader.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, pipenv_reader.read(manifest, demand));
            }
        }
    }
}

/// Shared workspace matcher for dependency overrides and membership rows.
pub(crate) type Patterns<I> = domain::patterns::service::PatternsService<I>;
/// The provider's package path and file indexing policies.
type Packages<I, W> = domain::packages::service::PackagesService<W, I>;
/// Dependencies bound to the same matcher and package policies.
type Dependencies<I, W> =
    domain::dependencies::service::DependenciesService<Packages<I, W>, W, Unresolved<I>, I>;
/// Project graph used for both registration paths and test substitutions.
pub(crate) type ProviderProject<R, C, N, I, W> = ProjectContract<
    R,
    C,
    N,
    I,
    domain::manifests::service::ManifestsService<I>,
    LinksService<Packages<I, W>, I>,
    domain::project_namespace::service::ProjectNamespaceService<I>,
    domain::merging::service::MergingService<I, Packages<I, W>>,
    Dependencies<I, W>,
    Packages<I, W>,
    ryo_language::ProjectContextService,
    ryo_language::SymbolTableService,
>;
/// Bind the workspace reader to the linked recorder.
pub(crate) fn packages<I>(kit: &I) -> Packages<I, Patterns<I>>
where
    I: Instruments,
{
    Packages::new(Patterns::new(kit.clone()), kit.clone())
}
/// Bind package dependencies to the same workspace and name policies.
pub(crate) fn dependencies<I>(kit: &I) -> Dependencies<I, Patterns<I>>
where
    I: Instruments,
{
    Dependencies::new(
        packages(kit),
        Patterns::new(kit.clone()),
        unresolved(kit),
        kit.clone(),
    )
}
/// Compose demand, package and namespace operations with the selected external ports.
pub(crate) fn project_with<R, C, N, I, W>(
    matcher: W,
    readers: R,
    module_context: C,
    notes: N,
    instruments: I,
) -> ProviderProject<R, C, N, I, W>
where
    W: domain::patterns::interface::MatchWorkspaces + Clone + Send + Sync + 'static,
    R: ReaderFactory,
    C: outbound::module_context::interface::ModuleContextPort,
    N: outbound::notes::interface::NotesPort,
    I: Instruments,
{
    let packages = Packages::new(matcher.clone(), instruments.clone());
    ProjectContract::new(ProjectPorts {
        manifests: domain::manifests::service::ManifestsService::new(instruments.clone()),
        links: LinksService::new(packages.clone(), instruments.clone()),
        namespace: domain::project_namespace::service::ProjectNamespaceService::new(
            instruments.clone(),
        ),
        merging: domain::merging::service::MergingService::new(
            packages.clone(),
            instruments.clone(),
        ),
        dependencies: Dependencies::new(
            packages.clone(),
            matcher,
            unresolved(&instruments),
            instruments.clone(),
        ),
        packages,
        context: ryo_language::ProjectContextService,
        symbols: ryo_language::SymbolTableService,
        language: language(instruments.clone()),
        readers,
        module_context,
        notes,
        instruments,
    })
}
/// Bind project discovery, manifest readers and note decoding for both entry points.
pub(crate) fn build_project<I>(
    instruments: I,
) -> ProviderProject<
    impl ReaderFactory,
    impl outbound::module_context::interface::ModuleContextPort,
    impl outbound::notes::interface::NotesPort,
    I,
    Patterns<I>,
>
where
    I: Instruments,
{
    project_with(
        Patterns::new(instruments.clone()),
        project_readers(&instruments),
        filesystem(instruments.clone()),
        postcard(instruments.clone()),
        instruments,
    )
}

/// Select all five manifest adapters for the provider's package and dependency grammar.
pub(crate) fn project_readers<I>(instruments: &I) -> impl ReaderFactory + use<I>
where
    I: Instruments,
{
    PythonReaderFactory {
        packages: packages(instruments),
        dependencies: dependencies(instruments),
        instruments: instruments.clone(),
    }
}

/// Share one ancestry policy across disk and host-supplied module context.
pub(crate) fn filesystem<I>(
    instruments: I,
) -> impl outbound::module_context::interface::ModuleContextPort
where
    I: Instruments,
{
    outbound::module_context::factory::filesystem(
        domain::module_context::service::ModuleContextService::new(instruments.clone()),
        instruments,
    )
}
