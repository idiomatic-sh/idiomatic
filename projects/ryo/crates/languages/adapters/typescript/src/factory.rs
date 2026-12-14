//! Link or register this provider with caller-supplied dependencies.

use crate::domain::catalogs::{
    interface::Catalogs,
    service::CatalogsService,
    types::{CatalogResolver, RequirementReader},
};
use crate::domain::language::constants::NAME;
use crate::domain::links::{interface::Links, service::LinksService, types::LinkResolver};
use crate::domain::packages::types::PackageAssembler;
use crate::domain::packages::{interface::Packages, service::PackagesService};
use crate::domain::syntax::types::Stretch;
use crate::inbound::use_cases::project;
use crate::inbound::use_cases::walk::readers::fills;
use crate::inbound::use_cases::walk::readers::fills::interface::{
    Readers, RelationReadersServicePort,
};
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::{
    EmbeddedReadersServicePort, WalkPorts, blocks_to_stretches, markup_of,
};
use crate::outbound::embedded::adapters::{svelte, vue};
use crate::outbound::embedded::interface::EmbeddedOutboundPort;
use crate::outbound::manifest_reading::adapters::{bun, npm, pnpm, tsconfig};
use crate::outbound::notes::adapters::postcard;
use crate::types::ProjectPorts;
use ryo_language::{ByteSlice, Instruments, Recognition, SourcePath};

/// Static composition of TypeScript's Vue and Svelte embedded-script host adapters.
pub(crate) struct TypeScriptEmbeddedReaders<V, S> {
    /// Script reader for Vue components.
    pub(crate) vue: V,
    /// Script reader for Svelte components.
    pub(crate) svelte: S,
}

impl<V: EmbeddedOutboundPort + 'static, S: EmbeddedOutboundPort + 'static>
    EmbeddedReadersServicePort for TypeScriptEmbeddedReaders<V, S>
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

/// Bind the selected inputs once and construct a walk for each reader.
pub(crate) fn build_walk<I, L, S, V>(
    instruments: I,
    language: impl Fn(I) -> L + Send + Sync + 'static,
    tree_readers: impl Fn(I) -> (V, S) + Send + Sync + 'static,
) -> impl ryo_language::WalkFactoryServicePort<
    Worker: ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>,
>
where
    I: Instruments,
    L: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    V: crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    S: crate::domain::syntax_reading::interface::SyntaxReadingServicePort<Instruments = I>,
{
    move || {
        build_worker(
            instruments.clone(),
            language(instruments.clone()),
            tree_readers(instruments.clone()),
        )
    }
}

/// Bind a single file view for both opening the tree and reading it.
pub(crate) fn tree_readers<I>(
    instruments: I,
) -> (
    impl crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    impl crate::domain::syntax_reading::interface::SyntaxReadingServicePort<Instruments = I>,
)
where
    I: Instruments,
{
    let views = crate::domain::file_view::factory::new(instruments.clone());
    let syntax = crate::domain::syntax_reading::factory::new(instruments, views.clone());
    (views, syntax)
}

/// Bind the readers shared by every file visited on this worker.
pub(crate) fn relation_readers<I, V, S, M, K>(
    instruments: &I,
    (views, syntax): (V, S),
    model: M,
    keys: K,
) -> impl RelationReadersServicePort<I> + use<I, V, S, M, K>
where
    I: Instruments,
    K: ryo_language::Keys + Clone + Send + Sync + 'static,
    M: crate::domain::model::interface::ModelServicePort<Instruments = I>,
    V: crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    S: crate::domain::syntax_reading::interface::SyntaxReadingServicePort<Instruments = I>,
{
    use crate::domain;
    use crate::domain::relations::collections::relations as rows;
    let kit = || instruments.clone();
    let view = || views.clone();
    let tree = || syntax.clone();
    let assembly = domain::word_assembly::factory::new(kit());
    let names = domain::name_facts::factory::new(kit(), view(), tree(), assembly.clone());
    let facts = || names.clone();
    let scopes = domain::scopes::factory::new(kit(), view(), tree(), facts());
    let bindings = domain::bindings::factory::new(kit(), tree(), facts(), scopes.clone());
    let arguments = domain::call_argument_reader::factory::new(kit(), view(), tree(), facts());
    let imports = domain::imports::factory::new(kit(), view(), tree(), facts(), scopes.clone());
    let prologues = domain::prologues::factory::new(kit(), view(), tree(), facts());
    let shapes = domain::expression_shapes::factory::new(
        kit(),
        view(),
        tree(),
        facts(),
        model.clone(),
        keys,
    );
    let decorations =
        domain::decorations::factory::new(kit(), view(), tree(), facts(), assembly.clone());
    let visibilities = domain::visibilities::factory::new(kit(), view(), tree(), facts(), assembly);
    let resolutions =
        domain::resolutions::factory::new(kit(), view(), tree(), facts(), bindings.clone());
    let patterns = domain::patterns::factory::new(kit(), view(), tree());
    Readers {
        comment: rows::comment::factory::new(kit(), view(), facts()),
        numeric_literal: rows::numeric_literal::factory::new(kit(), tree()),
        string_literal: rows::string_literal::factory::new(
            kit(),
            view(),
            tree(),
            facts(),
            scopes.clone(),
        ),
        parameter: rows::parameter::factory::new(kit(), facts()),
        call_argument: rows::call_argument::factory::new(kit(), arguments),
        function: rows::function::factory::new(kit(), scopes.clone()),
        compiler_feature: rows::compiler_feature::factory::new(kit(), view(), tree()),
        decorates: rows::decorates::factory::new(kit(), decorations),
        static_import: rows::static_import::factory::new(kit(), imports),
        defines: rows::defines::factory::new(kit(), view(), tree(), facts(), bindings.clone()),
        reference: rows::reference::factory::new(kit(), view(), tree(), facts(), scopes.clone()),
        scope: rows::scope::factory::new(kit(), scopes.clone()),
        annotates: rows::annotates::factory::new(kit(), facts()),
        assigns: rows::assigns::factory::new(kit(), view(), facts(), scopes.clone()),
        directive: rows::directive::factory::new(kit(), prologues),
        static_call: rows::static_call::factory::new(
            kit(),
            view(),
            tree(),
            facts(),
            scopes.clone(),
        ),
        visibility: rows::visibility::factory::new(kit(), visibilities),
        inherits: rows::inherits::factory::new(kit(), facts()),
        expression_shape: rows::expression_shape::factory::new(kit(), shapes),
        resolves: rows::resolves::factory::new(kit(), resolutions),
        binding_read: rows::binding_read::factory::new(
            kit(),
            view(),
            tree(),
            names,
            scopes.clone(),
            bindings.clone(),
        ),
        binding_use: rows::binding_use::factory::new(kit(), view(), tree(), scopes, bindings),
        syntax_error: rows::syntax_error::factory::new(kit(), view()),
        flow_block: rows::flow_block::factory::new(kit()),
        flow_edge: rows::flow_edge::factory::new(kit(), tree()),
        flow_member: rows::flow_member::factory::new(kit(), view()),
        flow_step: rows::flow_step::factory::new(kit(), view(), syntax),
        pattern_syntax: rows::pattern_syntax::factory::new(kit(), patterns.clone()),
        pattern_child: rows::pattern_child::factory::new(kit(), patterns.clone()),
        pattern_parse: rows::pattern_parse::factory::new(kit(), patterns),
        source_location: rows::source_location::factory::new(kit(), views, model),
    }
}

/// Builds the concrete TypeScript walk wired with Oxc, embedded adapters, notes codec, and kit.
fn build_worker<I>(
    instruments: I,
    language: impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    (views, syntax_reader): (
        impl crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
        impl crate::domain::syntax_reading::interface::SyntaxReadingServicePort<Instruments = I>,
    ),
) -> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>
where
    I: Instruments,
{
    let keys = ryo_language::KeysService;
    let indexes = crate::domain::model::factory::new(instruments.clone(), keys);
    crate::inbound::use_cases::walk::factory::new(WalkPorts {
        fields: crate::domain::fields::factory::new(instruments.clone()),
        indexes: indexes.clone(),
        fills: fills::factory::new(
            instruments.clone(),
            relation_readers(
                &instruments,
                (views.clone(), syntax_reader.clone()),
                indexes,
                keys,
            ),
        ),
        language,
        views,
        syntax: crate::outbound::syntax::adapters::oxc_parser::factory::new(
            instruments.clone(),
            numbered_fields(instruments.clone()),
            ryo_language::SourceTextService::owned(instruments.clone()),
            // Flow reparses the same input without counting it as a new source read.
            ryo_language::TreesService,
        ),
        embedded: TypeScriptEmbeddedReaders {
            vue: vue::factory::new(instruments.clone()),
            svelte: svelte::factory::new(instruments.clone()),
        },
        notes: WalkNotes {
            facts: crate::domain::fact_notes::factory::new(syntax_reader, instruments.clone()),
            codec: postcard::factory::new(instruments.clone()),
        },
        instruments,
    })
}

/// Builds the concrete TypeScript project reader wired with its manifest readers and notes codec.
pub(crate) fn build_project<I, F, C>(
    instruments: I,
    dependencies: ryo_language::ProjectDependencies<F, C>,
) -> impl ryo_language::project::interface::ProjectUseCase<
    Derived = crate::domain::links::types::Linked,
    PerFile = ryo_language::NoPerFileProject,
>
where
    I: Instruments,
    F: ryo_language::FilesServicePort + Send + Sync + 'static,
    C: ryo_language::ProjectContextServicePort + Send + Sync + 'static,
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
    project::factory::new(
        instruments.clone(),
        ProjectPorts {
            files: dependencies.files,
            manifests: crate::domain::manifests::service::ManifestsService::new(
                instruments.clone(),
            ),
            packages,
            catalogs,
            links,
            context: dependencies.context,
            npm: npm::factory::new(
                instruments.clone(),
                PackagesService,
                CatalogsService,
                requirements,
            ),
            pnpm: pnpm::factory::new(instruments.clone(), PackagesService, CatalogsService),
            bun: bun::factory::new(instruments.clone(), CatalogsService),
            tsconfig: tsconfig::factory::new(instruments.clone(), PackagesService),
            notes: postcard::factory::new(instruments),
        },
    )
}

/// Registers TypeScript's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if TypeScript's fixed vocabulary contains an empty or duplicate entry.
pub fn new<I, F, C, R>(
    instruments: I,
    dependencies: ryo_language::ProjectDependencies<F, C>,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, ryo_language::FixedNamesError>
where
    I: Instruments,
    F: ryo_language::FilesServicePort + Send + Sync + 'static,
    C: ryo_language::ProjectContextServicePort + Send + Sync + 'static,
    R: ryo_language::LanguageRegistration<I>,
{
    let walk = build_walk(
        instruments.clone(),
        crate::domain::language::factory::new,
        tree_readers,
    );
    let project = build_project(instruments.clone(), dependencies);
    ryo_language::link!(
        NAME,
        walk: walk,
        project: project,
        manifests: crate::types::TypeScriptManifests,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}

/// Bind child placement and holder classification once for the worker.
pub(crate) fn numbered_fields<I>(
    instruments: I,
) -> impl crate::domain::numbered_fields::interface::NumberedFieldsServicePort<Instruments = I>
where
    I: Instruments,
{
    let placing = crate::domain::field_placing::factory::new(instruments.clone());
    let holding = crate::domain::field_holding::factory::new(instruments.clone(), placing.clone());
    crate::domain::numbered_fields::factory::new(instruments, placing, holding)
}
