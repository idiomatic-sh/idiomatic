//! Link or register this provider with caller-supplied dependencies.

use crate::domain::links::types::Linked;
use crate::domain::{assignments, definitions, scopes, signatures, slots, specs};
use ryo_language::project::interface::ProjectUseCase;

use crate::domain::definitions::types::DeclarationReaders;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::links::{interface::Links as _, service::LinksService};
use crate::domain::modules::{interface::Modules as _, service::ModulesService};

use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::signature_lookup::interface::SignatureLookupServicePort;
use crate::domain::spec_lookup::interface::SpecLookupServicePort;
use crate::domain::string_token::interface::StringTokenServicePort;

use crate::inbound::use_cases::walk::readers::fills::interface::RelationReadersServicePort;

use crate::outbound::manifest_reading::adapters::gomod;
use ryo_language::{
    BoundWalkServicePort as _, Instruments, TextRoles, WalkDependenciesServicePort,
};

/// Bind the selected inputs once and construct a walk for each reader.
pub(crate) fn build_walk<I, D, Words, Lookup, Cells, Text, Terms, Diagnostics>(
    instruments: I,
    dependencies: D,
) -> impl ryo_language::WalkFactoryServicePort<
    Worker: ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>,
>
where
    I: Instruments,
    D: WalkDependenciesServicePort<I>,
    D::Worker:
        Fn(I) -> TextRoles<Words, Lookup, Cells, Text, Diagnostics, Terms> + Send + Sync + 'static,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Lookup: ryo_language::TreeLookup,
    Cells: ryo_language::Cells + Clone + Send + Sync + 'static,
    Text: ryo_language::Trees + Send + Sync + 'static,
    Terms: ryo_language::Terms + Clone + Send + Sync + 'static,
    Diagnostics: ryo_language::DiagnosticRows + Send + Sync + 'static,
{
    let selected = D::Bound::from((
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
            build_readers,
        ),
    ));
    move || crate::inbound::use_cases::walk::factory::new(instruments.clone(), selected.parts())
}

/// Select the catalog readers once for this worker.
pub(crate) fn build_readers<I, Words, G, N, V, R, C, H, P, K, D, Decoder>(
    (instruments, projection_kit): (I, K),
    dictionaries: Words,
    crate::types::GoStringReaders { tokens, literals }: crate::types::GoStringReaders<
        '_,
        G,
        Decoder,
    >,
    terms: N,
    views: V,
    traversal: DeclarationReaders<R, C, H, P>,
    diagnostics: D,
) -> impl RelationReadersServicePort<I> + use<I, Words, G, N, V, R, C, H, P, K, D, Decoder>
where
    I: Instruments,
    Decoder:
        crate::domain::literals::interface::LiteralsServicePort + Clone + Send + Sync + 'static,
    K: Instruments,
    D: ryo_language::DiagnosticRows + Send + Sync + 'static,
    C: ScopeLookupServicePort + Clone + Send + Sync + 'static,
    H: SignatureLookupServicePort + Clone + Send + Sync + 'static,
    P: SpecLookupServicePort + Clone + Send + Sync + 'static,
    R: FieldsServicePort + Clone + Send + Sync + 'static,
    V: FileViewServicePort<I> + Clone + Send + Sync + 'static,
    G: StringTokenServicePort + Clone + Send + Sync + 'static,
    N: ryo_language::Terms + Clone + Send + Sync + 'static,
    Words: ryo_language::Dictionaries<Instruments = I>,
{
    use crate::domain::relations::collections::relations::{
        self, annotates, call_argument, comment, defines, function, parameter, resolves,
        static_call, static_import,
    };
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
    crate::inbound::use_cases::walk::readers::fills::interface::Readers {
        annotates: annotates::factory::new(instruments.clone(), views.clone(), definitions()),
        assigns: relations::assigns::factory::new(instruments.clone(), definitions()),
        call_argument: call_argument::factory::new(
            instruments.clone(),
            views.clone(),
            names.clone(),
        ),
        comment: comment::factory::new(instruments.clone(), views.clone(), names.clone()),
        defines: defines::factory::new(instruments.clone(), views.clone(), definitions()),
        directive: relations::directive::factory::new(
            instruments.clone(),
            views.clone(),
            crate::domain::constraints::factory::new(projection_kit.clone(), names.clone()),
        ),
        entry: relations::entry::factory::new(
            instruments.clone(),
            lines.clone(),
            views.clone(),
            names.clone(),
        ),
        function: function::factory::new(
            instruments.clone(),
            views.clone(),
            signature_rows.clone(),
        ),
        inherits: relations::inherits::factory::new(
            instruments.clone(),
            views.clone(),
            names.clone(),
            traversal.fields.clone(),
            traversal.signatures.clone(),
        ),
        mapping: relations::mapping::factory::new(instruments.clone(), lines),
        parameter: parameter::factory::new(instruments.clone(), views.clone(), signature_rows),
        reference: relations::reference::factory::new(
            instruments.clone(),
            views.clone(),
            slots::factory::new(
                projection_kit.clone(),
                names.clone(),
                assignments(projection_kit),
                traversal,
            ),
        ),
        resolves: resolves::factory::new(instruments.clone(), views.clone(), resolutions),
        scope: relations::scope::factory::new(instruments.clone(), scope_rows),
        source_location: relations::source_location::factory::new(
            instruments.clone(),
            views.clone(),
        ),
        static_call: static_call::factory::new(instruments.clone(), views.clone(), names.clone()),
        static_import: static_import::factory::new(
            instruments.clone(),
            views.clone(),
            names.clone(),
        ),
        string_literal: relations::string_literal::factory::new(
            instruments.clone(),
            views,
            names.clone(),
        ),
        syntax_error: relations::syntax_error::factory::new(instruments.clone(), diagnostics),
    }
}

/// Builds the concrete Go project reader wired with its manifest reader and notes codec.
pub(crate) fn build_project<I, F, C>(
    instruments: I,
    dependencies: ryo_language::ProjectDependencies<F, C>,
) -> impl ProjectUseCase<Derived = Linked, PerFile = ryo_language::NoPerFileProject>
where
    I: Instruments,
    F: ryo_language::FilesServicePort + Send + Sync + 'static,
    C: ryo_language::ProjectContextServicePort + Send + Sync + 'static,
{
    crate::inbound::use_cases::project::factory::new(
        instruments.clone(),
        dependencies,
        crate::domain::manifests::factory::new(instruments.clone()),
        LinksService.resolver(instruments.clone()),
        ModulesService.assembler(instruments.clone()),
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
pub fn new<I, F, C, R, D, Words, Lookup, Cells, Text, Terms, Diagnostics>(
    instruments: I,
    dependencies: D,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, ryo_language::FixedNamesError>
where
    I: Instruments,
    F: ryo_language::FilesServicePort + Send + Sync + 'static,
    C: ryo_language::ProjectContextServicePort + Send + Sync + 'static,
    D: WalkDependenciesServicePort<I>,
    D::Project: Fn() -> ryo_language::ProjectDependencies<F, C>,
    D::Worker:
        Fn(I) -> TextRoles<Words, Lookup, Cells, Text, Diagnostics, Terms> + Send + Sync + 'static,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Lookup: ryo_language::TreeLookup,
    Cells: ryo_language::Cells + Clone + Send + Sync + 'static,
    Text: ryo_language::Trees + Send + Sync + 'static,
    Terms: ryo_language::Terms + Clone + Send + Sync + 'static,
    Diagnostics: ryo_language::DiagnosticRows + Send + Sync + 'static,
    R: ryo_language::LanguageRegistration<I>,
{
    let project_inputs = dependencies.project();
    let walk = build_walk(instruments.clone(), dependencies);
    let project = build_project(instruments.clone(), project_inputs);
    ryo_language::link!(
        crate::domain::language::constants::NAME,
        walk: walk,
        project: project,
        manifests: crate::types::GoManifests,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}
