#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub(crate) mod inbound;
pub(crate) mod outbound;

mod domain;
mod types;

pub use types::TypescriptPoint;

#[cfg(test)]
pub(crate) mod cases;

#[cfg(test)]
pub(crate) mod fixtures;

#[cfg(test)]
mod lib_test;

use crate::domain::catalogs::{
    interface::Catalogs,
    service::CatalogsService,
    types::{CatalogResolver, RequirementReader},
};
use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::field_placing::interface::FindOperators as _;
use crate::domain::field_placing::{interface::FieldPlacing, service::FieldPlacingService};
use crate::domain::fields::interface::OrderedFieldNames as _;
use crate::domain::fields::{interface::Fields, service::FieldsService};
use crate::domain::file_view::interface::{FileView, WriteDiagnostics as _};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::language::constants::{NAME, TYPESCRIPT_MANIFESTS};
use crate::domain::model::interface::IndexLines as _;
use crate::domain::model::{interface::Model, service::ModelService};
use crate::domain::packages::constants::SEPARATOR;
use crate::domain::packages::types::{Fact, ManifestPath, PackageAssembler};
use crate::domain::packages::{interface::Packages, service::PackagesService};
use crate::domain::patterns::interface::{DetectCarriers as _, Patterns};
use crate::domain::patterns::service::PatternsService;
use crate::domain::relations::interface::RelationReaders;
use crate::domain::syntax::types::Stretch;
use crate::domain::syntax_reading::interface::SyntaxReading;
use crate::domain::syntax_reading::interface::WriteNumbers as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::inbound::use_cases::project::use_case::{
    ManifestReaders, ProjectContract, ProjectPorts,
};
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::{
    EmbeddedReaders, WalkPorts, blocks_to_stretches, markup_of,
};
use crate::outbound::embedded::factory::{svelte, vue};
use crate::outbound::embedded::interface::EmbeddedPort;
use crate::outbound::manifest_reading::factory::{bun, npm, pnpm, tsconfig};
use crate::outbound::manifest_reading::interface::ManifestReadingPort;
use crate::outbound::notes::factory::postcard;

use domain::links::{interface::Links, service::LinksService, types::LinkResolver};
use ryo_language::{
    ByteSlice, FilePath, FixedNamesError, Instruments, LanguageConnection, LanguageRegistration,
    ManifestFile, ManifestName, NameText, Recognition, Refused, SourcePath, ToolMessage,
};

/// Static composition of TypeScript's Vue and Svelte embedded-script host adapters.
struct TypeScriptEmbeddedReaders<V, S> {
    /// Script reader for Vue components.
    vue: V,
    /// Script reader for Svelte components.
    svelte: S,
}

impl<V: EmbeddedPort + 'static, S: EmbeddedPort + 'static> EmbeddedReaders
    for TypeScriptEmbeddedReaders<V, S>
{
    fn claims(&self, path: SourcePath<'_>) -> Recognition {
        if self.vue.claims(path) == Recognition::Reads
            || self.svelte.claims(path) == Recognition::Reads
        {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }

    fn stretches<'a>(
        &self,
        path: SourcePath<'_>,
        source: ByteSlice<'a>,
    ) -> Option<Vec<Stretch<'a>>> {
        if self.vue.claims(path) == Recognition::Reads {
            return Some(match markup_of(source) {
                Ok(markup) => blocks_to_stretches(&self.vue.blocks(markup)),
                Err(_invalid_utf8) => Vec::new(),
            });
        }
        if self.svelte.claims(path) == Recognition::Reads {
            return Some(match markup_of(source) {
                Ok(markup) => blocks_to_stretches(&self.svelte.blocks(markup)),
                Err(_invalid_utf8) => Vec::new(),
            });
        }
        None
    }
}

/// Runs one manifest reader over `manifest` when its basename matches, recording facts or a deduplicated refusal.
fn read_with_adapter<A>(
    adapter: &A,
    candidates: &[FilePath],
    file_name: Option<NameText<'_>>,
    manifest: &ManifestFile,
    facts: &mut Vec<Fact>,
    refused: &mut Vec<Refused>,
) where
    A: ManifestReadingPort,
{
    if !adapter
        .claims()
        .iter()
        .any(|name| Some(<&str>::from(*name)) == file_name.map(<&str>::from))
    {
        return;
    }
    match adapter.declared(outbound::manifest_reading::types::ManifestRequest {
        manifest,
        candidates,
    }) {
        Ok(declared) => facts.push(Fact {
            manifest: ManifestPath(manifest.path.as_ref().to_owned().into()),
            about: adapter.about(manifest),
            declared,
        }),
        Err(error) => {
            if !refused.iter().any(|entry| entry.path == manifest.path) {
                refused.push(Refused {
                    path: manifest.path.clone(),
                    reason: ToolMessage::from(error.to_string()),
                });
            }
        }
    }
}

/// Static composition of TypeScript's four manifest readers (`npm`, `pnpm`, `bun`, `tsconfig`).
struct TypeScriptManifestReaders<N, P, B, T> {
    /// npm and Yarn package manifests.
    npm: N,
    /// pnpm workspaces.
    pnpm: P,
    /// Bun catalogs.
    bun: B,
    /// TypeScript project configuration.
    tsconfig: T,
}

impl<N, P, B, T> ManifestReaders for TypeScriptManifestReaders<N, P, B, T>
where
    N: ManifestReadingPort + 'static,
    P: ManifestReadingPort + 'static,
    B: ManifestReadingPort + 'static,
    T: ManifestReadingPort + 'static,
{
    fn manifests(&self) -> &'static [ManifestName] {
        TYPESCRIPT_MANIFESTS
    }

    fn read_all(
        &self,
        candidates: &[FilePath],
        manifests: &[ManifestFile],
        facts: &mut Vec<Fact>,
        refused: &mut Vec<Refused>,
    ) {
        for manifest in manifests {
            let file_name = manifest
                .path
                .as_ref()
                .rsplit(SEPARATOR)
                .next()
                .map(NameText::from);
            read_with_adapter(&self.npm, candidates, file_name, manifest, facts, refused);
            read_with_adapter(&self.pnpm, candidates, file_name, manifest, facts, refused);
            read_with_adapter(&self.bun, candidates, file_name, manifest, facts, refused);
            read_with_adapter(
                &self.tsconfig,
                candidates,
                file_name,
                manifest,
                facts,
                refused,
            );
        }
    }
}

/// Bind the two grammar passes to the same placement policy and worker kit.
fn numbered_fields<I>(instruments: I) -> impl domain::numbered_fields::interface::NumberedFields
where
    I: Instruments,
{
    let placing = FieldPlacingService;
    let holding =
        domain::field_holding::service::FieldHoldingService::new(instruments.clone(), placing);
    let finder = <FieldPlacingService as FieldPlacing>::Finder::<I>::new(instruments.clone());
    domain::numbered_fields::service::NumberedFieldsService::new(
        instruments,
        placing,
        holding,
        finder,
    )
}

/// Compose the relation readers once for the lifetime of the linked walk.
fn relation_readers<I, N, S, V>(
    instruments: I,
    names: N,
    syntax: S,
    views: V,
) -> impl RelationReaders
where
    I: Instruments,
    N: domain::name_facts::interface::NameFacts + Clone + Send + Sync,
    S: SyntaxReading + Clone + Send + Sync,
    V: FileView<Kit = I> + Clone + Send + Sync,
    V::Encoding: Clone + Send + Sync,
    S::Numbers<I, V, ryo_language::DecodedService>: Send + Sync,
    V::Diagnostics<ryo_language::DiagnosticRowsService<V::Encoding, I>>: Send + Sync,
{
    let readers = domain::file_view::types::SyntaxReaders {
        names: names.clone(),
        syntax: syntax.clone(),
        views: views.clone(),
    };
    let scopes = domain::scopes::service::ScopesService::new(instruments.clone(), readers.clone());
    let bindings = domain::bindings::service::BindingsService::new(
        instruments.clone(),
        names.clone(),
        syntax.clone(),
        scopes.clone(),
    );
    let numbers = S::Numbers::<I, V, ryo_language::DecodedService>::new(
        instruments.clone(),
        views.clone(),
        ryo_language::DecodedService,
    );
    let diagnostics = V::Diagnostics::<ryo_language::DiagnosticRowsService<V::Encoding, I>>::new(
        instruments.clone(),
        views.encoding().clone(),
        ryo_language::DiagnosticRowsService::new(views.encoding().clone(), instruments.clone()),
    );
    let lines = <ModelService as Model>::Lines::<I>::new(instruments.clone());
    domain::relations::interface::RelationParts {
        decorations: domain::decorations::service::DecorationsService::new(
            instruments.clone(),
            readers.clone(),
        ),
        imports: domain::imports::service::ImportsService::new(
            instruments.clone(),
            readers.clone(),
            scopes.clone(),
        ),
        patterns: PatternsService::new(instruments.clone(), syntax.clone(), views.clone()),
        prologues: domain::prologues::service::ProloguesService::new(
            instruments.clone(),
            readers.clone(),
        ),
        resolutions: domain::resolutions::service::ResolutionsService::new(
            instruments.clone(),
            readers.clone(),
            bindings.clone(),
        ),
        visibilities: domain::visibilities::service::VisibilitiesService::new(
            instruments.clone(),
            readers.clone(),
        ),
        arguments: domain::call_argument_reader::service::CallArgumentReaderService::new(
            instruments.clone(),
            readers.clone(),
        ),
        shapes: domain::expression_shapes::service::ExpressionShapesService::new(
            instruments.clone(),
            readers,
            ModelService,
            ryo_language::KeyBatchService::new(ryo_language::KeysService, instruments.clone()),
        ),
        numbers,
        diagnostics,
        flow: ryo_language::author::concepts::flow::service::FlowWordsService::new(
            ryo_language::FlowService,
            instruments,
        ),
        model: ModelService,
        lines,
        scopes,
        bindings,
        names,
        syntax,
        views,
    }
}

/// Builds the concrete TypeScript walk wired with Oxc, embedded adapters, notes codec, and kit.
fn build_walk<I>(
    instruments: I,
) -> TypeScriptWalk<
    WalkPorts<
        impl outbound::syntax::interface::SyntaxPort<I>,
        impl EmbeddedReaders,
        impl outbound::notes::interface::NotesPort,
        I,
        impl domain::language::interface::Language,
        impl domain::file_view::interface::OpenFile<I>,
        impl domain::fact_notes::interface::FactNotes,
        impl Model,
        ryo_language::FillService<I, ryo_language::CatalogService, impl RelationReaders>,
        impl domain::fields::interface::OrderedFieldNames,
        impl domain::patterns::interface::DetectCarriers,
    >,
>
where
    I: Instruments,
{
    // The provider root selects independent readers, both recording on the linked kit.
    let eager_source = ryo_language::SourceTextService::owned(instruments.clone());
    let lazy_kit = instruments.clone();
    let lazy_source = move || ryo_language::SourceTextService::owned(lazy_kit.clone());
    let views = FileViewService::new(instruments.clone(), ryo_language::CellsService);
    let names = domain::name_facts::service::NameFactsService::new(
        SyntaxReadingService,
        views.clone(),
        ryo_language::TermsService,
        instruments.clone(),
    );
    let carriers = <PatternsService<
        I,
        SyntaxReadingService,
        FileViewService<I, ryo_language::CellsService>,
    > as Patterns>::Carriers::<ryo_language::TreesService>::new(
        ryo_language::TreesService
    );
    let fields =
        <FieldsService as Fields>::Vocabulary::<I>::new(instruments.clone(), FieldsService);
    TypeScriptWalk {
        ports: WalkPorts {
            carriers,
            views: views.clone(),
            fields,
            fills: ryo_language::FillService::with_readers(
                ryo_language::CatalogService,
                instruments.clone(),
                relation_readers(
                    instruments.clone(),
                    names.clone(),
                    SyntaxReadingService,
                    views,
                ),
            ),
            language: domain::language::service::LanguageService::new(instruments.clone()),
            model: ModelService,
            syntax: oxc_parser(
                instruments.clone(),
                FieldsService,
                numbered_fields(instruments.clone()),
                ryo_language::DecodedService,
                lazy_source,
                eager_source,
            ),
            embedded: TypeScriptEmbeddedReaders {
                vue: vue(instruments.clone()),
                svelte: svelte(instruments.clone()),
            },
            notes: WalkNotes {
                facts: FactNotesService::new(instruments.clone(), names, SyntaxReadingService),
                codec: postcard(instruments.clone()),
            },
            instruments,
        },
    }
}

/// Builds the concrete TypeScript project reader wired with its manifest readers and notes codec.
fn build_project<I>(
    instruments: I,
) -> ProjectContract<
    I,
    ProjectPorts<
        impl ManifestReaders,
        impl outbound::notes::interface::NotesPort,
        impl domain::manifests::interface::Manifests,
        impl domain::packages::interface::AssemblePackages,
        impl domain::catalogs::interface::ResolveCatalogs,
        impl domain::links::interface::ResolveLinks,
        impl ryo_language::ProjectContext,
        impl ryo_language::Files,
    >,
>
where
    I: Instruments,
{
    let requirements = RequirementReader {
        packages: PackagesService,
    };
    let packages: <PackagesService as Packages>::Assembler<I, _> = PackageAssembler {
        declarations: PackagesService,
        instruments: instruments.clone(),
    };
    let catalogs: <CatalogsService as Catalogs>::Resolver<I, _, _> = CatalogResolver {
        requirements,
        instruments: instruments.clone(),
        packages: PackagesService,
    };
    let links: <LinksService as Links>::Resolver<I, _> = LinkResolver {
        instruments: instruments.clone(),
        links: LinksService,
        packages: PackagesService,
    };
    ProjectContract::new(
        instruments.clone(),
        ProjectPorts {
            files: ryo_language::FilesService::new(instruments.clone()),
            manifests: domain::manifests::service::ManifestsService::new(instruments.clone()),
            packages,
            catalogs,
            links,
            context: ryo_language::ProjectContextService,
            readers: TypeScriptManifestReaders {
                npm: npm(
                    instruments.clone(),
                    PackagesService,
                    CatalogsService,
                    requirements,
                ),
                pnpm: pnpm(instruments.clone(), PackagesService, CatalogsService),
                bun: bun(instruments.clone(), CatalogsService),
                tsconfig: tsconfig(instruments.clone(), PackagesService),
            },
            notes: postcard(instruments),
        },
    )
}

/// The TypeScript language, composed over its ports: what an edge links to read TypeScript and JavaScript.
///
/// # Errors
///
/// Returns `FixedNamesError` if the language's fixed vocabulary contains an empty or duplicate entry.
pub fn linked<I>(instruments: I) -> Result<LanguageConnection<I>, FixedNamesError>
where
    I: Instruments,
{
    let walk = build_walk(instruments.clone());
    let project = build_project(instruments.clone());
    ryo_language::link!(
        NAME,
        walk: walk,
        project: project,
        manifests: inbound::use_cases::project::use_case::TypeScriptManifests,
        dictionaries: ryo_language::DictionaryFactory::new(instruments.clone()),
        instruments: instruments,
    )
}

/// Registers the TypeScript language's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if the language's fixed vocabulary contains an empty or duplicate entry.
pub fn register<I, R>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, FixedNamesError>
where
    I: Instruments,
    R: LanguageRegistration<I>,
{
    let walk = build_walk(instruments.clone());
    let project = build_project(instruments.clone());
    ryo_language::link!(
        NAME,
        walk: walk,
        project: project,
        manifests: inbound::use_cases::project::use_case::TypeScriptManifests,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}

/// Select Oxc passes and bind each to the provider kit.
fn oxc_parser<I, F, N, D, T, E>(
    instruments: I,
    fields: F,
    roles: N,
    decoded: D,
    lazy: impl Fn() -> T,
    source: E,
) -> impl outbound::syntax::interface::SyntaxPort<
    I,
    Scratch = outbound::syntax::adapters::oxc_parser::types::OxcWalkScratch,
>
where
    I: Instruments,
    F: Fields + Send + Sync,
    N: domain::numbered_fields::interface::NumberedFields + Send + Sync,
    D: ryo_language::Decoded + Send + Sync,
    T: ryo_language::Trees + Send + Sync,
    E: ryo_language::Trees + Send + Sync,
{
    use outbound::syntax::adapters::oxc_parser::{
        adapter::ParserPasses, arena::service::ArenaService, flow::service::FlowService,
        patterns::service::PatternsService, projection::service::ProjectionService,
        semantics::service::SemanticsService, writer::service::WriterService,
    };
    let arena = ArenaService::new(instruments.clone());
    let passes = ParserPasses {
        flow: FlowService::new(
            instruments.clone(),
            lazy(),
            arena.clone(),
            SemanticsService::new(instruments.clone(), lazy()),
        ),
        projection: ProjectionService::new(instruments.clone(), arena.clone()),
        writer: WriterService::new(instruments.clone(), fields, roles, decoded, arena.clone()),
        semantics: SemanticsService::new(instruments.clone(), lazy()),
        patterns: PatternsService::new(instruments.clone(), lazy()),
        arena,
    };
    outbound::syntax::factory::oxc_parser(instruments, source, passes)
}
