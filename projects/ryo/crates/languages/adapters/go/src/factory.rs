//! Link or register this provider with caller-supplied dependencies.

use crate::domain::definitions::types::DeclarationReaders;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::links::types::Linked;
use crate::domain::literals::interface::LiteralsServicePort;
use crate::domain::relations::collections::relations;
use crate::domain::relations::collections::relations::{
    annotates, call_argument, comment, defines, function, parameter, resolves, static_call,
    static_import,
};
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::signature_lookup::interface::SignatureLookupServicePort;
use crate::domain::spec_lookup::interface::SpecLookupServicePort;
use crate::domain::string_token::interface::StringTokenServicePort;
use crate::domain::{assignments, definitions, scopes, signatures, slots, specs};
use crate::inbound::use_cases::walk::readers::fills::interface::{
    Readers, RelationReadersServicePort,
};
use crate::outbound::manifest_reading::adapters::gomod;
use crate::types::GoStringReaders;
use crate::types::ReaderKits;
use ryo_language::CatalogServicePort;
use ryo_language::CellsServicePort as CellsPort;
use ryo_language::DescriptionServicePort;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::TermsServicePort as TermsPort;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort as DiagnosticRows;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::concepts::provider::interface::ProviderServicePort;
use ryo_language::project::concepts::provider::types::NoPerFileReader as NoPerFileProject;
use ryo_language::project::interface::ProjectServicePort;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::bound_walk::interface::BoundWalkServicePort as _;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort;
use ryo_language::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
/// Bind the selected inputs once and construct a walk for each reader.
pub(crate) fn build_walk<I, D, Words, Lookup, Cells, Text, Terms, Diagnostics>(
    instruments: I,
    dependencies: D,
) -> impl WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>
where
    I: Instruments,
    D: Fn(I) -> TextRoles<Words, Lookup, Cells, Text, Diagnostics, Terms> + Send + Sync + 'static,
    Words: Dictionaries<Instruments = I>,
    Lookup: TreeLookup,
    Cells: CellsPort + Clone + Send + Sync + 'static,
    Text: Trees + Send + Sync + 'static,
    Terms: TermsPort + Clone + Send + Sync + 'static,
    Diagnostics: DiagnosticRows + Send + Sync + 'static,
{
    let selected = ryo_language::walk::concepts::bound_walk::factory::new(
        instruments.clone(),
        dependencies,
        (
            crate::outbound::syntax::adapters::tree_sitter_go::factory::new,
            crate::domain::language::factory::new,
            crate::domain::syntax::factory::new,
            crate::inbound::use_cases::walk::readers::fills::factory::new,
            crate::outbound::notes::adapters::postcard::factory::new,
            crate::domain::string_token::factory::new,
            crate::domain::fields::factory::new,
            crate::domain::scope_lookup::factory::new,
            crate::domain::signature_lookup::factory::new,
            crate::domain::spec_lookup::factory::new,
            crate::domain::siblings::factory::new,
            crate::domain::roles::factory::new,
            crate::domain::file_view::factory::new,
            crate::domain::grammar::factory::new,
            crate::domain::pieces::factory::new,
            crate::domain::declarations::factory::new,
            crate::domain::expressions::factory::new,
            crate::domain::statements::factory::new,
            crate::domain::tree_shapes::factory::new,
            crate::domain::modfile::factory::new,
            crate::domain::literals::factory::new,
            crate::domain::fact_notes::factory::new,
            crate::domain::buffers::factory::new,
            build_readers,
        ),
    );
    move || crate::inbound::use_cases::walk::factory::new(instruments.clone(), selected.parts())
}

/// Select the catalog readers once for this worker.
pub(crate) fn build_readers<I, Words, G, N, V, R, C, H, P, K, D, Decoder>(
    ReaderKits {
        worker: instruments,
        projection: projection_kit,
    }: ReaderKits<I, K>,
    dictionaries: Words,
    GoStringReaders { tokens, literals }: GoStringReaders<'_, G, Decoder>,
    terms: N,
    views: V,
    traversal: DeclarationReaders<R, C, H, P>,
    diagnostics: D,
) -> impl RelationReadersServicePort<I> + use<I, Words, G, N, V, R, C, H, P, K, D, Decoder>
where
    I: Instruments,
    Decoder: LiteralsServicePort + Clone + Send + Sync + 'static,
    K: Instruments,
    D: DiagnosticRows + Send + Sync + 'static,
    C: ScopeLookupServicePort + Clone + Send + Sync + 'static,
    H: SignatureLookupServicePort + Clone + Send + Sync + 'static,
    P: SpecLookupServicePort + Clone + Send + Sync + 'static,
    R: FieldsServicePort + Clone + Send + Sync + 'static,
    V: FileViewServicePort<I> + Clone + Send + Sync + 'static,
    G: StringTokenServicePort + Clone + Send + Sync + 'static,
    N: TermsPort + Clone + Send + Sync + 'static,
    Words: Dictionaries<Instruments = I>,
{
    let names = crate::domain::go_names::factory::new(
        instruments.clone(),
        dictionaries,
        terms,
        tokens.clone(),
        literals.clone(),
        traversal.scopes.clone(),
    );
    let lines = crate::domain::module_lines::factory::new(instruments.clone(), literals);
    let scope_rows = scopes::factory::new(projection_kit.clone(), traversal.scopes.clone());
    let signature_rows = signatures::factory::new(
        projection_kit.clone(),
        traversal.signatures.clone(),
        names.clone(),
    );
    let resolutions = specs::factory::new(
        projection_kit.clone(),
        traversal.specs.clone(),
        names.clone(),
    );
    let assignments =
        |kit| assignments::factory::new(kit, tokens.clone(), traversal.scopes.clone());
    let definitions = || {
        definitions::factory::new(
            instruments.clone(),
            names.clone(),
            tokens.clone(),
            assignments(projection_kit.clone()),
            traversal.clone(),
        )
    };
    Readers {
        annotates: annotates::factory::new(instruments.clone(), definitions()),
        assigns: relations::assigns::factory::new(instruments.clone(), definitions()),
        call_argument: call_argument::factory::new(instruments.clone(), names.clone()),
        comment: comment::factory::new(instruments.clone(), names.clone()),
        defines: defines::factory::new(instruments.clone(), definitions()),
        directive: relations::directive::factory::new(
            instruments.clone(),
            crate::domain::constraints::factory::new(projection_kit.clone(), names.clone()),
        ),
        entry: relations::entry::factory::new(instruments.clone(), lines.clone(), names.clone()),
        function: function::factory::new(instruments.clone(), signature_rows.clone()),
        inherits: relations::inherits::factory::new(
            instruments.clone(),
            names.clone(),
            traversal.fields.clone(),
            traversal.signatures.clone(),
        ),
        mapping: relations::mapping::factory::new(instruments.clone(), names.clone(), lines),
        parameter: parameter::factory::new(instruments.clone(), signature_rows),
        reference: relations::reference::factory::new(
            instruments.clone(),
            slots::factory::new(
                projection_kit.clone(),
                names.clone(),
                assignments(projection_kit),
                traversal,
            ),
        ),
        resolves: resolves::factory::new(instruments.clone(), resolutions),
        scope: relations::scope::factory::new(instruments.clone(), scope_rows),
        source_location: relations::source_location::factory::new(instruments.clone(), views),
        static_call: static_call::factory::new(instruments.clone(), names.clone()),
        static_import: static_import::factory::new(instruments.clone(), names.clone()),
        string_literal: relations::string_literal::factory::new(instruments.clone(), names.clone()),
        syntax_error: relations::syntax_error::factory::new(instruments.clone(), diagnostics),
    }
}

/// Builds the concrete Go project reader wired with its manifest reader and notes codec.
pub(crate) fn build_project<I, F, C>(
    instruments: I,
    dependencies: ProjectDependencies<F, C>,
) -> impl ProviderServicePort<Derived = Linked, PerFile = NoPerFileProject>
where
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
{
    let modules = crate::domain::modules::factory::new(instruments.clone());
    crate::inbound::use_cases::project::factory::new(
        instruments.clone(),
        dependencies,
        crate::domain::manifests::factory::new(instruments.clone()),
        crate::domain::links::factory::new(instruments.clone(), modules.clone()),
        modules,
        gomod::factory::new(
            crate::domain::literals::factory::new(instruments.clone()),
            instruments.clone(),
        ),
        crate::outbound::notes::adapters::postcard::factory::new(instruments),
    )
}

/// Registers Go's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if Go's fixed vocabulary contains an empty or duplicate entry.
pub fn new<
    I,
    ProjectSelection,
    WorkerPolicy,
    F,
    C,
    R,
    D,
    Words,
    Lookup,
    Cells,
    Text,
    Terms,
    Diagnostics,
    RegistrationWords,
    Encoder,
    Catalog,
    Description,
>(
    dependencies: D,
    dictionaries: RegistrationWords,
    cells: Encoder,
    catalog: Catalog,
    description: Description,
    registrar: &R,
) -> Result<
    LanguageConnection<
        impl NumberedServicePort
        + 'static
        + use<
            I,
            ProjectSelection,
            WorkerPolicy,
            F,
            C,
            R,
            D,
            Words,
            Lookup,
            Cells,
            Text,
            Terms,
            Diagnostics,
            RegistrationWords,
            Encoder,
            Catalog,
            Description,
        >,
        impl LinkedServicePort
        + 'static
        + use<
            I,
            ProjectSelection,
            WorkerPolicy,
            F,
            C,
            R,
            D,
            Words,
            Lookup,
            Cells,
            Text,
            Terms,
            Diagnostics,
            RegistrationWords,
            Encoder,
            Catalog,
            Description,
        >,
    >,
    FixedNamesError,
>
where
    Description: DescriptionServicePort + Send + Sync + 'static,
    Catalog: CatalogServicePort + Send + Sync + 'static,
    Encoder: CellsPort + Send + Sync + 'static,
    RegistrationWords: Dictionaries<Instruments = I>,
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
    D: ProjectServicePort<
            I,
            ProjectSelection,
            WorkerPolicy,
            Project = ProjectSelection,
            Worker = WorkerPolicy,
        >,
    D::Project: Fn() -> ProjectDependencies<F, C>,
    D::Worker:
        Fn(I) -> TextRoles<Words, Lookup, Cells, Text, Diagnostics, Terms> + Send + Sync + 'static,
    Words: Dictionaries<Instruments = I>,
    Lookup: TreeLookup,
    Cells: CellsPort + Clone + Send + Sync + 'static,
    Text: Trees + Send + Sync + 'static,
    Terms: TermsPort + Clone + Send + Sync + 'static,
    Diagnostics: DiagnosticRows + Send + Sync + 'static,
    R: RegistrarServicePort,
{
    let project_inputs = dependencies.project();
    let selection = ProjectServicePort::into_worker(dependencies);
    let instruments = selection.instruments;
    let walk = build_walk(instruments.clone(), selection.worker);
    let project = build_project(instruments.clone(), project_inputs);
    ryo_language::link!(
        crate::domain::language::constants::NAME,
        walk: walk,
        project: project,
        manifests: crate::types::GoManifests,

        dictionaries: dictionaries,
        cells: cells,
        catalog: catalog,
        description: description,
        instruments: instruments,
        register: registrar,
    )
}
