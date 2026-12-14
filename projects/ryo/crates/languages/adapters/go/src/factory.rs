//! Link or register this provider with caller-supplied dependencies.

use crate::domain::grammar::interface::GrammarServicePort;
use crate::domain::links::types::Linked;
use crate::domain::pieces::interface::{PieceOrderingServicePort, PiecesServicePort};
use crate::domain::tree_shapes::interface::TreeShapesServicePort;
use crate::domain::{assignments, definitions};
use ryo_language::project::interface::ProjectUseCase;

use crate::domain::definitions::types::{DeclarationReaders, TraversalRows};
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::links::{interface::Links as _, service::LinksService};
use crate::domain::modules::{interface::Modules as _, service::ModulesService};
use crate::domain::roles::interface::RolesServicePort;
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::signature_lookup::interface::SignatureLookupServicePort;
use crate::domain::signatures::interface::SignaturesServicePort;
use crate::domain::spec_lookup::interface::SpecLookupServicePort;
use crate::domain::specs::interface::SpecsServicePort;
use crate::domain::string_token::interface::StringTokenServicePort;
use crate::inbound::use_cases::walk;
use crate::inbound::use_cases::walk::readers::fills::{
    self,
    interface::{Readers, RelationReadersServicePort},
};
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::manifest_reading::factory::gomod;
use crate::outbound::notes::factory::postcard;
use ryo_language::{Cells as _, Instruments};

/// Bind the parser and the string token reader for each worker.
pub(crate) fn build_walk<I, L, N, G>(
    instruments: I,
    language: impl Fn(I) -> L + Send + Sync + 'static,
    names: impl Fn() -> N + Clone + Send + Sync + 'static,
    tokens: impl Fn(I) -> G + Send + Sync + 'static,
) -> impl ryo_language::WalkFactoryServicePort<
    Worker: ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>,
>
where
    I: Instruments,
    L: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    G: StringTokenServicePort + Clone + Send + Sync + 'static,
    N: crate::domain::go_names::interface::GoNames + Clone + Send + Sync + 'static,
{
    move || {
        let traversal = DeclarationReaders {
            fields: crate::domain::fields::factory::new(instruments.clone()),
            scopes: crate::domain::scope_lookup::factory::new(instruments.clone()),
            signatures: crate::domain::signature_lookup::factory::new(instruments.clone()),
            specs: crate::domain::spec_lookup::factory::new(instruments.clone()),
        };
        let rows = TraversalRows {
            scopes: crate::domain::scopes::factory::new(
                instruments.clone(),
                traversal.scopes.clone(),
            ),
            signatures: crate::domain::signatures::factory::new(
                instruments.clone(),
                traversal.signatures.clone(),
                names(),
            ),
            resolutions: crate::domain::specs::factory::new(
                instruments.clone(),
                traversal.specs.clone(),
                names(),
            ),
        };
        build_worker(
            instruments.clone(),
            language(instruments.clone()),
            tokens(instruments.clone()),
            names.clone(),
            traversal,
            rows,
            crate::domain::roles::factory::new(
                instruments.clone(),
                crate::domain::siblings::factory::new(instruments.clone()),
            ),
        )
    }
}

/// Builds the concrete Go walk wired with its parser, notes codec, and measuring kit.
pub(crate) fn build_worker<I, G, N, R, C, H, P, S, F, W>(
    instruments: I,
    language: impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    tokens: G,
    names: impl Fn() -> N,
    traversal: DeclarationReaders<R, C, H, P>,
    rows: TraversalRows<S, F, W>,
    fields: impl RolesServicePort + Send + Sync + 'static,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>
where
    S: ScopesServicePort + Send + Sync + 'static,
    F: SignaturesServicePort + Clone + Send + Sync + 'static,
    W: SpecsServicePort + Send + Sync + 'static,
    C: ScopeLookupServicePort + Clone + Send + Sync + 'static,
    H: SignatureLookupServicePort + Clone + Send + Sync + 'static,
    P: SpecLookupServicePort + Clone + Send + Sync + 'static,
    R: FieldsServicePort + Clone + Send + Sync + 'static,
    I: Instruments,
    G: StringTokenServicePort + Clone + Send + Sync + 'static,
    N: crate::domain::go_names::interface::GoNames + Send + Sync + 'static,
{
    let views = crate::domain::file_view::factory::new(instruments.clone(), |file, at| {
        ryo_language::CellsService.node_id(file, at)
    });

    let readers = relation_readers(&instruments, &tokens, names, views.clone(), traversal, rows);
    let grammar = crate::domain::grammar::factory::new(instruments.clone());
    let (shapes, order) = tree_shapes(
        instruments.clone(),
        grammar.clone(),
        crate::domain::pieces::factory::new,
    );
    walk::factory::new(WalkPorts {
        fields,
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
            codec: postcard(instruments.clone()),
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
pub(crate) fn relation_readers<I, G, N, A, V, R, C, H, P, S, F, W>(
    instruments: &I,
    tokens: &G,
    names: A,
    views: V,
    traversal: DeclarationReaders<R, C, H, P>,
    rows: TraversalRows<S, F, W>,
) -> impl RelationReadersServicePort<I> + use<I, G, N, A, V, R, C, H, P, S, F, W>
where
    I: Instruments,
    S: ScopesServicePort + Send + Sync + 'static,
    F: SignaturesServicePort + Clone + Send + Sync + 'static,
    W: SpecsServicePort + Send + Sync + 'static,
    C: ScopeLookupServicePort + Clone + Send + Sync + 'static,
    H: SignatureLookupServicePort + Clone + Send + Sync + 'static,
    P: SpecLookupServicePort + Clone + Send + Sync + 'static,
    R: FieldsServicePort + Clone + Send + Sync + 'static,
    V: FileViewServicePort<I> + Clone + Send + Sync + 'static,
    A: Fn() -> N,
    G: StringTokenServicePort + Clone + Send + Sync + 'static,
    N: crate::domain::go_names::interface::GoNames + Send + Sync + 'static,
{
    use crate::domain::relations::collections::relations::{self, annotates, defines};
    let definitions = || {
        definitions::factory::new(
            instruments.clone(),
            names(),
            tokens.clone(),
            assignments::factory::new(
                instruments.clone(),
                tokens.clone(),
                traversal.scopes.clone(),
            ),
            traversal.clone(),
        )
    };
    let scopes = traversal.scopes.clone();
    let name_writer = || {
        crate::domain::go_names::factory::new(
            instruments.clone(),
            names(),
            tokens.clone(),
            crate::domain::literals::factory::new(
                instruments.clone(),
                crate::domain::literals::service::LiteralsService,
            ),
            scopes.clone(),
        )
    };
    Readers {
        annotates: annotates::factory::new(instruments.clone(), views.clone(), definitions()),
        assigns: relations::assigns::factory::new(instruments.clone(), definitions()),
        call_argument: relations::call_argument::factory::new(
            instruments.clone(),
            views.clone(),
            name_writer(),
        ),
        comment: relations::comment::factory::new(instruments.clone(), views.clone(), names()),
        defines: defines::factory::new(instruments.clone(), views.clone(), definitions()),
        directive: relations::directive::factory::new(instruments.clone(), views.clone()),
        entry: relations::entry::factory::new(instruments.clone(), views.clone(), names()),
        function: relations::function::factory::new(
            instruments.clone(),
            views.clone(),
            rows.signatures.clone(),
        ),
        inherits: relations::inherits::factory::new(
            instruments.clone(),
            views.clone(),
            names(),
            traversal.fields.clone(),
            traversal.signatures.clone(),
        ),
        mapping: relations::mapping::factory::new(instruments.clone()),
        parameter: relations::parameter::factory::new(
            instruments.clone(),
            views.clone(),
            rows.signatures,
        ),
        reference: relations::reference::factory::new(
            instruments.clone(),
            views.clone(),
            crate::domain::slots::factory::new(instruments.clone(), names(), traversal),
        ),
        resolves: relations::resolves::factory::new(
            instruments.clone(),
            views.clone(),
            rows.resolutions,
        ),
        scope: relations::scope::factory::new(instruments.clone(), rows.scopes),
        source_location: relations::source_location::factory::new(
            instruments.clone(),
            views.clone(),
        ),
        static_call: relations::static_call::factory::new(
            instruments.clone(),
            views.clone(),
            name_writer(),
        ),
        static_import: relations::static_import::factory::new(
            instruments.clone(),
            views.clone(),
            name_writer(),
        ),
        string_literal: relations::string_literal::factory::new(
            instruments.clone(),
            views,
            name_writer(),
        ),
        syntax_error: relations::syntax_error::factory::new(instruments.clone()),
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
        gomod(instruments.clone()),
        postcard(instruments),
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
        crate::domain::language::factory::new,
        || crate::domain::go_names::service::GoNamesService,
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
