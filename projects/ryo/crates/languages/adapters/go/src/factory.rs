//! Link or register this provider with caller-supplied dependencies.

use crate::domain::grammar::interface::GrammarServicePort;
use crate::domain::links::types::Linked;
use crate::domain::pieces::interface::{PieceOrderingServicePort, PiecesServicePort};
use crate::domain::tree_shapes::interface::TreeShapesServicePort;
use crate::domain::{assignments, definitions, scopes, signatures, slots, specs};
use ryo_language::project::interface::ProjectUseCase;

use crate::domain::definitions::types::DeclarationReaders;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::links::{interface::Links as _, service::LinksService};
use crate::domain::modules::{interface::Modules as _, service::ModulesService};
use crate::domain::roles::interface::RolesServicePort;
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::signature_lookup::interface::SignatureLookupServicePort;
use crate::domain::spec_lookup::interface::SpecLookupServicePort;
use crate::domain::string_token::interface::StringTokenServicePort;
use crate::inbound::use_cases::walk;
use crate::inbound::use_cases::walk::readers::fills::{
    self,
    interface::{Readers, RelationReadersServicePort},
};
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::manifest_reading::adapters::gomod;
use ryo_language::{Cells as _, Instruments};

/// Bind the parser and the string token reader for each worker.
pub(crate) fn build_walk<I, L, N, G>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    language: impl Fn(I) -> L + Send + Sync + 'static,
    terms: N,
    tokens: impl Fn(I) -> G + Send + Sync + 'static,
) -> impl ryo_language::WalkFactoryServicePort<
    Worker: ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>,
>
where
    I: Instruments,
    L: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    G: StringTokenServicePort + Clone + Send + Sync + 'static,
    N: ryo_language::Terms + Clone + Send + Sync + 'static,
{
    move || {
        let traversal = DeclarationReaders {
            fields: crate::domain::fields::factory::new(instruments.clone()),
            scopes: crate::domain::scope_lookup::factory::new(instruments.clone()),
            signatures: crate::domain::signature_lookup::factory::new(instruments.clone()),
            specs: crate::domain::spec_lookup::factory::new(instruments.clone()),
        };
        build_worker(
            instruments.clone(),
            dictionaries.clone(),
            language(instruments.clone()),
            tokens(instruments.clone()),
            terms.clone(),
            traversal,
            instruments.clone(),
            crate::domain::roles::factory::new(
                instruments.clone(),
                crate::domain::siblings::factory::new(instruments.clone()),
            ),
        )
    }
}

/// Builds the concrete Go walk wired with its parser, notes codec, and measuring kit.
pub(crate) fn build_worker<I, G, N, R, C, H, P, K>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    language: impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    tokens: G,
    terms: N,
    traversal: DeclarationReaders<R, C, H, P>,
    projection_kit: K,
    classifier: impl RolesServicePort + Send + Sync + 'static,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>
where
    K: Instruments,
    C: ScopeLookupServicePort + Clone + Send + Sync + 'static,
    H: SignatureLookupServicePort + Clone + Send + Sync + 'static,
    P: SpecLookupServicePort + Clone + Send + Sync + 'static,
    R: FieldsServicePort + Clone + Send + Sync + 'static,
    I: Instruments,
    G: StringTokenServicePort + Clone + Send + Sync + 'static,
    N: ryo_language::Terms + Clone + Send + Sync + 'static,
{
    let views = crate::domain::file_view::factory::new(instruments.clone(), |file, at| {
        ryo_language::CellsService.node_id(file, at)
    });

    let readers = relation_readers(
        &instruments,
        dictionaries.clone(),
        &tokens,
        terms,
        views.clone(),
        traversal,
        projection_kit,
    );
    let grammar = crate::domain::grammar::factory::new(instruments.clone());
    let (shapes, order) = tree_shapes(
        instruments.clone(),
        grammar.clone(),
        crate::domain::pieces::factory::new,
    );
    walk::factory::new(WalkPorts {
        fields: classifier,
        language,
        modfile: crate::domain::modfile::service::ModfileService::new(instruments.clone()),
        views,
        syntax: crate::outbound::syntax::adapters::tree_sitter_go::factory::new(
            instruments.clone(),
            ryo_language::SourceTextService::owned(instruments.clone()),
            grammar,
            shapes,
            order,
        ),
        fills: fills::factory::new(instruments.clone(), readers),
        notes: WalkNotes {
            facts: crate::domain::fact_notes::factory::new(tokens, instruments.clone()),
            codec: crate::outbound::notes::adapters::postcard::factory::new(instruments.clone()),
        },
        instruments,
    })
}

/// Share the worker's grammar and piece writer across all syntax projections.
pub(crate) fn tree_shapes<I, G, P>(
    instruments: I,
    grammar: G,
    writer: impl FnOnce(I, G) -> P,
) -> (
    impl TreeShapesServicePort + Send + Sync,
    impl PieceOrderingServicePort + Send + Sync,
)
where
    I: Instruments,
    G: GrammarServicePort + Clone + Send + Sync,
    P: PiecesServicePort + Clone + Send + Sync,
{
    use crate::domain::{declarations, expressions, statements, tree_shapes};
    let pieces = writer(instruments.clone(), grammar.clone());
    let declarations =
        declarations::factory::new(instruments.clone(), grammar.clone(), pieces.clone());
    let expressions = expressions::factory::new(
        instruments.clone(),
        grammar.clone(),
        pieces.clone(),
        declarations.clone(),
    );
    let statements = statements::factory::new(instruments.clone(), grammar.clone(), pieces.clone());
    let shapes = tree_shapes::factory::new(
        instruments,
        grammar,
        pieces.clone(),
        declarations,
        expressions,
        statements,
    );
    (shapes, pieces)
}

/// Select the catalog readers once for this worker.
pub(crate) fn relation_readers<
    I,
    Words: ryo_language::Dictionaries<Instruments = I>,
    G,
    N,
    V,
    R,
    C,
    H,
    P,
    K,
>(
    instruments: &I,
    dictionaries: Words,
    tokens: &G,
    terms: N,
    views: V,
    traversal: DeclarationReaders<R, C, H, P>,
    projection_kit: K,
) -> impl RelationReadersServicePort<I> + use<I, Words, G, N, V, R, C, H, P, K>
where
    I: Instruments,
    K: Instruments,
    C: ScopeLookupServicePort + Clone + Send + Sync + 'static,
    H: SignatureLookupServicePort + Clone + Send + Sync + 'static,
    P: SpecLookupServicePort + Clone + Send + Sync + 'static,
    R: FieldsServicePort + Clone + Send + Sync + 'static,
    V: FileViewServicePort<I> + Clone + Send + Sync + 'static,
    G: StringTokenServicePort + Clone + Send + Sync + 'static,
    N: ryo_language::Terms + Clone + Send + Sync + 'static,
{
    use crate::domain::relations::collections::relations::{
        self, annotates, call_argument, comment, defines, function, parameter, resolves,
        static_call, static_import,
    };
    let names = crate::domain::go_names::factory::new(
        instruments.clone(),
        dictionaries.clone(),
        terms,
        tokens.clone(),
        crate::domain::literals::factory::new(
            instruments.clone(),
            crate::domain::literals::service::LiteralsService,
        ),
        traversal.scopes.clone(),
    );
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
        entry: relations::entry::factory::new(instruments.clone(), views.clone(), names.clone()),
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
        mapping: relations::mapping::factory::new(instruments.clone()),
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
        syntax_error: relations::syntax_error::factory::new(
            instruments.clone(),
            ryo_language::DiagnosticRowsService::new(instruments.clone(), dictionaries),
        ),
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
        crate::domain::manifests::service::ManifestsService::new(instruments.clone()),
        LinksService.resolver(instruments.clone()),
        ModulesService.assembler(instruments.clone()),
        gomod::factory::new(
            crate::domain::literals::service::LiteralsService,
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
        dictionaries.clone(),
        crate::domain::language::factory::new,
        ryo_language::TermsService,
        crate::domain::string_token::factory::new,
    );
    let project = build_project(instruments.clone(), dependencies);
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
