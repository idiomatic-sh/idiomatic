//! Link or register this provider with caller-supplied dependencies.

use crate::domain::catalogs::{
    interface::Catalogs,
    service::CatalogsService,
    types::{CatalogResolver, RequirementReader},
};
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::language::constants::{NAME, TYPESCRIPT_MANIFESTS};
use crate::domain::links::{interface::Links, service::LinksService, types::LinkResolver};
use crate::domain::packages::constants::SEPARATOR;
use crate::domain::packages::types::{Fact, ManifestPath, PackageAssembler};
use crate::domain::packages::{interface::Packages, service::PackagesService};
use crate::domain::relations::collections::relations;
use crate::domain::syntax::types::Stretch;
use crate::inbound::use_cases::project::use_case::{
    ManifestReaders, ProjectContract, ProjectPorts,
};
use crate::inbound::use_cases::walk::readers::fills;
use crate::inbound::use_cases::walk::readers::fills::interface::{
    Readers, RelationReadersServicePort,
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
use ryo_language::{
    ByteSlice, FilePath, Instruments, ManifestFile, ManifestName, NameText, Recognition, Refused,
    SourcePath, ToolMessage,
};

/// Static composition of TypeScript's Vue and Svelte embedded-script host adapters.
pub(crate) struct TypeScriptEmbeddedReaders<V, S> {
    /// Script reader for Vue components.
    pub(crate) vue: V,
    /// Script reader for Svelte components.
    pub(crate) svelte: S,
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
    match adapter.declared(crate::outbound::manifest_reading::types::ManifestRequest {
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

/// Bind the selected inputs once and construct a walk for each reader.
pub(crate) fn build_walk<I, L, S>(
    instruments: I,
    language: impl Fn(I) -> L + Send + Sync + 'static,
    syntax_reader: impl Fn() -> S + Send + Sync + 'static,
) -> impl ryo_language::WalkFactoryServicePort<
    Worker: ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>,
>
where
    I: Instruments,
    L: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    S: crate::domain::syntax_reading::interface::SyntaxReading,
{
    move || {
        build_worker(
            instruments.clone(),
            language(instruments.clone()),
            syntax_reader(),
        )
    }
}

/// Bind the readers shared by every file visited on this worker.
pub(crate) fn relation_readers<I>(instruments: &I) -> impl RelationReadersServicePort<I> + use<I>
where
    I: Instruments,
{
    Readers {
        comment: relations::comment::factory::new(instruments.clone()),
        numeric_literal: relations::numeric_literal::factory::new(instruments.clone()),
        string_literal: relations::string_literal::factory::new(instruments.clone()),
        parameter: relations::parameter::factory::new(instruments.clone()),
        call_argument: relations::call_argument::factory::new(instruments.clone()),
        function: relations::function::factory::new(instruments.clone()),
        compiler_feature: relations::compiler_feature::factory::new(instruments.clone()),
        decorates: relations::decorates::factory::new(instruments.clone()),
        static_import: relations::static_import::factory::new(instruments.clone()),
        defines: relations::defines::factory::new(instruments.clone()),
        reference: relations::reference::factory::new(instruments.clone()),
        scope: relations::scope::factory::new(instruments.clone()),
        annotates: relations::annotates::factory::new(instruments.clone()),
        assigns: relations::assigns::factory::new(instruments.clone()),
        directive: relations::directive::factory::new(instruments.clone()),
        static_call: relations::static_call::factory::new(instruments.clone()),
        visibility: relations::visibility::factory::new(instruments.clone()),
        inherits: relations::inherits::factory::new(instruments.clone()),
        expression_shape: relations::expression_shape::factory::new(instruments.clone()),
        resolves: relations::resolves::factory::new(instruments.clone()),
        binding_read: relations::binding_read::factory::new(instruments.clone()),
        binding_use: relations::binding_use::factory::new(instruments.clone()),
        syntax_error: relations::syntax_error::factory::new(instruments.clone()),
        flow_block: relations::flow_block::factory::new(instruments.clone()),
        flow_edge: relations::flow_edge::factory::new(instruments.clone()),
        flow_member: relations::flow_member::factory::new(instruments.clone()),
        flow_step: relations::flow_step::factory::new(instruments.clone()),
        pattern_syntax: relations::pattern_syntax::factory::new(instruments.clone()),
        pattern_child: relations::pattern_child::factory::new(instruments.clone()),
        pattern_parse: relations::pattern_parse::factory::new(instruments.clone()),
        source_location: relations::source_location::factory::new(instruments.clone()),
    }
}

/// Builds the concrete TypeScript walk wired with Oxc, embedded adapters, notes codec, and kit.
fn build_worker<I>(
    instruments: I,
    language: impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    syntax_reader: impl crate::domain::syntax_reading::interface::SyntaxReading,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>
where
    I: Instruments,
{
    crate::inbound::use_cases::walk::factory::new(WalkPorts {
        fields: crate::domain::fields::factory::new(
            instruments.clone(),
            crate::domain::fields::service::FieldsService,
        ),
        fills: fills::factory::new(instruments.clone(), relation_readers(&instruments)),
        language,
        views: FileViewService.opener(instruments.clone()),
        syntax: crate::outbound::syntax::adapters::oxc_parser::factory::new(
            instruments.clone(),
            ryo_language::SourceTextService::owned(instruments.clone()),
            // Flow reparses the same input without counting it as a new source read.
            ryo_language::TreesService,
        ),
        embedded: TypeScriptEmbeddedReaders {
            vue: vue(instruments.clone()),
            svelte: svelte(instruments.clone()),
        },
        notes: WalkNotes {
            facts: crate::domain::fact_notes::factory::new(syntax_reader, instruments.clone()),
            codec: postcard(instruments.clone()),
        },
        instruments,
    })
}

/// Builds the concrete TypeScript project reader wired with its manifest readers and notes codec.
pub(crate) fn build_project<I>(
    instruments: I,
    files: impl ryo_language::Files + Send + Sync + 'static,
) -> ProjectContract<
    I,
    ProjectPorts<
        impl ManifestReaders,
        impl crate::outbound::notes::interface::NotesPort,
        impl crate::domain::manifests::interface::Manifests,
        impl crate::domain::packages::interface::AssemblePackages,
        impl crate::domain::catalogs::interface::ResolveCatalogs,
        impl crate::domain::links::interface::ResolveLinks,
        impl ryo_language::ProjectContext,
        impl ryo_language::Files + Send + Sync,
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
            files,
            manifests: crate::domain::manifests::service::ManifestsService::new(
                instruments.clone(),
            ),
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

/// Registers TypeScript's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if TypeScript's fixed vocabulary contains an empty or duplicate entry.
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
        || crate::domain::syntax_reading::service::SyntaxReadingService,
    );
    let project = build_project(instruments.clone(), dependencies);
    ryo_language::link!(
        NAME,
        walk: walk,
        project: project,
        manifests: crate::inbound::use_cases::project::use_case::TypeScriptManifests,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}
