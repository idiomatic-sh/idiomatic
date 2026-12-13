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
    interface::Catalogs as _, service::CatalogsService, types::RequirementReader,
};
use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::field_placing::service::FieldPlacingService;
use crate::domain::fields::service::FieldsService;
use crate::domain::file_view::interface::{FileView, WriteDiagnostics as _};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::language::constants::{NAME, TYPESCRIPT_MANIFESTS};
use crate::domain::manifests::interface::{Manifests as _, RowParts, RowReaders};
use crate::domain::model::{interface::Model, service::ModelService};
use crate::domain::packages::constants::SEPARATOR;
use crate::domain::packages::types::{Fact, ManifestPath};
use crate::domain::packages::{
    interface::Packages,
    service::{MergeDeclarations, PackagesService},
};
use crate::domain::patterns::interface::{DetectCarriers as _, Patterns};
use crate::domain::patterns::service::PatternsService;
use crate::domain::relations::interface::RelationReaders;
use crate::domain::syntax::types::{Stretch, Written};
use crate::domain::syntax_reading::interface::SyntaxReading;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::inbound::use_cases::project::use_case::{
    ManifestReaders, ProjectContract, ProjectPorts,
};
use crate::inbound::use_cases::walk::service::ScriptSelectionService;
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::{EmbeddedReaders, ScriptSelection, WalkPorts};
use crate::outbound::embedded::factory::{svelte, vue};
use crate::outbound::embedded::interface::EmbeddedPort;
use crate::outbound::embedded::types::{BlockLanguage, Markup};
use crate::outbound::manifest_reading::factory::{bun, npm, pnpm, tsconfig};
use crate::outbound::manifest_reading::interface::ManifestReadingPort;
use crate::outbound::notes::factory::postcard;
use crate::outbound::syntax::composition::build_oxc_parser;
use domain::links::{interface::Links as _, service::LinksService};
use ryo_language::{ByteSlice, Count, Recognition, SourcePath};
use ryo_language::{
    FilePath, FixedNamesError, Instruments, LanguageConnection, LanguageRegistration, ManifestFile,
    ManifestName, NameText, Refused, ToolMessage,
};

/// Converts embedded adapter blocks into domain `Stretch` values.
fn blocks_to_stretches<'a>(blocks: &outbound::embedded::types::Blocks<'a>) -> Vec<Stretch<'a>> {
    blocks
        .0
        .iter()
        .map(|block| Stretch {
            start: Count::from(block.start.0),
            text: ByteSlice::from(block.text.0.as_bytes()),
            written: match block.dialect {
                BlockLanguage::Script => Written::Script,
                BlockLanguage::TypeScript => Written::TypeScript,
                BlockLanguage::Tsx => Written::Tsx,
            },
        })
        .collect()
}

/// Accept only complete UTF-8 hosts so extracted spans always refer to the original bytes.
fn markup_of(source: ByteSlice<'_>) -> Result<Markup<'_>, std::str::Utf8Error> {
    std::str::from_utf8(<&[u8]>::from(source)).map(Markup)
}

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
    let placing = FieldPlacingService::new(instruments.clone());
    let holding = domain::field_holding::service::FieldHoldingService::new(
        instruments.clone(),
        placing.clone(),
    );
    domain::numbered_fields::service::NumberedFieldsService::new(instruments, placing, holding)
}

/// Compose the relation readers once for the lifetime of the linked walk.
fn relation_readers<I, N, S, V, M, K>(
    instruments: I,
    names: N,
    syntax: S,
    views: V,
    model: M,
    keys: K,
) -> impl RelationReaders
where
    I: Instruments,
    N: domain::name_facts::interface::NameFacts + Clone + Send + Sync,
    S: SyntaxReading + Clone + Send + Sync,
    V: FileView<Kit = I> + Clone + Send + Sync,
    V::Encoding: Clone + Send + Sync,
    S::Numbers: Send + Sync,
    M: Model + Clone + Send + Sync,
    M::Lines: Send + Sync,
    K: ryo_language::Keys + Send + Sync,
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
    let numbers = syntax.clone().into_numbers();
    let diagnostics = V::Diagnostics::<ryo_language::DiagnosticRowsService<V::Encoding, I>>::new(
        instruments.clone(),
        views.encoding().clone(),
        ryo_language::DiagnosticRowsService::new(views.encoding().clone(), instruments.clone()),
    );
    let lines = model.lines();
    domain::relations::interface::RelationParts {
        flags: domain::syntax::service::SyntaxService::new(instruments.clone()),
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
            model.clone(),
            ryo_language::KeyBatchService::new(keys, instruments.clone()),
        ),
        numbers,
        diagnostics,
        flow: ryo_language::author::concepts::flow::service::FlowWordsService::new(
            ryo_language::FlowService,
            instruments,
        ),
        model,
        lines,
        scopes,
        bindings,
        names,
        syntax,
        views,
    }
}

/// Builds the concrete TypeScript walk wired with Oxc, embedded adapters, notes codec, and kit.
fn build_walk<I, K>(
    instruments: I,
    keys: K,
) -> TypeScriptWalk<
    WalkPorts<
        impl outbound::syntax::interface::SyntaxPort<I>,
        impl ScriptSelection,
        impl outbound::notes::interface::NotesPort,
        I,
        impl domain::file_view::interface::OpenFile<I>,
        impl domain::fact_notes::interface::FactNotes,
        impl Model,
        ryo_language::FillService<I, ryo_language::CatalogService, impl RelationReaders>,
        impl domain::fields::interface::Fields,
        impl domain::patterns::interface::DetectCarriers,
        impl domain::syntax::interface::Syntax,
    >,
>
where
    I: Instruments,
    K: ryo_language::Keys + Clone + Send + Sync + 'static,
{
    // The provider root selects independent readers, both recording on the linked kit.
    let eager_source = ryo_language::SourceTextService::owned(instruments.clone());
    let lazy_source = ryo_language::SourceTextService::owned(instruments.clone());
    let views = FileViewService::new(instruments.clone(), ryo_language::CellsService);
    let model = ModelService::new(instruments.clone(), keys.clone());
    let syntax = SyntaxReadingService::new(
        instruments.clone(),
        views.clone(),
        ryo_language::DecodedService,
    );
    let names = domain::name_facts::service::NameFactsService::new(
        syntax.clone(),
        views.clone(),
        ryo_language::TermsService,
        instruments.clone(),
    );
    let carriers = <PatternsService<
        I,
        SyntaxReadingService<
            I,
            FileViewService<I, ryo_language::CellsService>,
            ryo_language::DecodedService,
        >,
        FileViewService<I, ryo_language::CellsService>,
    > as Patterns>::Carriers::<ryo_language::TreesService>::new(
        ryo_language::TreesService
    );
    let fields = FieldsService::new(instruments.clone());
    TypeScriptWalk {
        ports: WalkPorts {
            grammar: domain::syntax::service::SyntaxService::new(instruments.clone()),
            carriers,
            views: views.clone(),
            fields,
            fills: ryo_language::FillService::with_readers(
                ryo_language::CatalogService,
                instruments.clone(),
                relation_readers(
                    instruments.clone(),
                    names.clone(),
                    syntax.clone(),
                    views,
                    model.clone(),
                    keys,
                ),
            ),
            model,
            syntax: build_oxc_parser(
                instruments.clone(),
                FieldsService::new(instruments.clone()),
                numbered_fields(instruments.clone()),
                ryo_language::DecodedService,
                lazy_source,
                eager_source,
            ),
            scripts: ScriptSelectionService::new(
                instruments.clone(),
                domain::language::service::LanguageService::new(instruments.clone()),
                TypeScriptEmbeddedReaders {
                    vue: vue(instruments.clone()),
                    svelte: svelte(instruments.clone()),
                },
            ),
            notes: WalkNotes {
                facts: FactNotesService::new(instruments.clone(), names, syntax),
                codec: postcard(instruments.clone()),
            },
            instruments,
        },
    }
}

/// Reader choices shared by the resolver and manifest items.
type ProjectReaders<I, P> =
    RowParts<P, CatalogsService<I, P, RequirementReader<P>>, LinksService<I, P>>;

/// Reader choices for the provider's test worker.
#[cfg(test)]
type QuietReaders = ProjectReaders<
    fixtures::contract::QuietKit,
    PackagesService<
        fixtures::contract::QuietKit,
        ryo_language::SymbolTableService,
        MergeDeclarations,
    >,
>;

/// Bind the TypeScript manifest adapters and row policy to a single worker.
fn build_project<I, P, R>(
    instruments: I,
    packages: P,
    select: impl FnOnce(ProjectReaders<I, P>) -> R,
) -> (
    ProjectContract<
        I,
        ProjectPorts<
            impl ManifestReaders,
            impl outbound::notes::interface::NotesPort,
            impl domain::manifests::interface::Manifests<Readers = R>,
            impl domain::packages::interface::AssemblePackages,
            impl domain::catalogs::interface::ResolveCatalogs,
            impl domain::links::interface::ResolveLinks,
            impl ryo_language::ProjectContext,
            impl ryo_language::Files,
        >,
    >,
    R,
)
where
    I: Instruments,
    P: Packages + Clone + Send + Sync + 'static,
    P::Assembler: Send + Sync,
    R: RowReaders + Clone,
{
    let requirements = RequirementReader {
        packages: packages.clone(),
    };
    let catalogs = CatalogsService::new(instruments.clone(), packages.clone(), requirements);
    let links = LinksService::new(instruments.clone(), packages.clone());
    let manifests = domain::manifests::service::ManifestsService::new(
        instruments.clone(),
        select(RowParts {
            packages: packages.clone(),
            catalogs: catalogs.clone(),
            links: links.clone(),
        }),
    );
    let readers = manifests.readers().clone();
    let project = ProjectContract::new(
        instruments.clone(),
        ProjectPorts {
            files: ryo_language::FilesService::new(instruments.clone()),
            manifests,
            packages: packages.assembler(),
            catalogs: catalogs.clone().into_resolver(),
            links: links.into_resolver(),
            context: ryo_language::ProjectContextService,
            readers: TypeScriptManifestReaders {
                npm: npm(
                    instruments.clone(),
                    packages.clone(),
                    catalogs.clone(),
                    catalogs.requirements().clone(),
                ),
                pnpm: pnpm(instruments.clone(), packages.clone(), catalogs.clone()),
                bun: bun(instruments.clone(), catalogs),
                tsconfig: tsconfig(instruments.clone(), packages),
            },
            notes: postcard(instruments),
        },
    );
    (project, readers)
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
    let walk = build_walk(instruments.clone(), ryo_language::KeysService);
    let (project, readers) = build_project(
        instruments.clone(),
        PackagesService::new(
            instruments.clone(),
            ryo_language::SymbolTableService,
            MergeDeclarations,
        ),
        core::convert::identity,
    );
    ryo_language::link!(
        NAME,
        walk: walk,
        project: project,
        manifests: inbound::use_cases::project::use_case::TypeScriptManifests,
        readers:readers,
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
    let walk = build_walk(instruments.clone(), ryo_language::KeysService);
    let (project, readers) = build_project(
        instruments.clone(),
        PackagesService::new(
            instruments.clone(),
            ryo_language::SymbolTableService,
            MergeDeclarations,
        ),
        core::convert::identity,
    );
    ryo_language::link!(
        NAME,
        walk: walk,
        project: project,
        manifests: inbound::use_cases::project::use_case::TypeScriptManifests,
        readers:readers,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}
