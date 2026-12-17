//! The contracts of the language over its own ports, for this crate's unit tests.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::tokens::interface::TokensServicePort;
use crate::domain::walked_targets::interface::WalkedTargetsServicePort;
use crate::fixtures::contract::QuietKit;
use crate::lib_test::wiring;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;

use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::Recognition;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;

use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::bound_walk::types::WalkParts;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort as SyntaxOutboundPort;
use ryo_language::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;

/// Use the production factory with quiet instruments for policy and reader checks.
pub(crate) fn linked()
-> Result<LanguageConnection<impl NumberedServicePort, impl LinkedServicePort>, FixedNamesError> {
    let kit = QuietKit;
    let dependencies = move || ProjectDependencies {
        files: ryo_language::author::concepts::files::factory::new(kit),
        context: ryo_language::author::concepts::project_context::factory::new(kit),
    };
    let dictionaries = ryo_provider_fixtures::dictionaries(kit);
    let trees = ryo_provider_fixtures::trees(QuietKit);
    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(&trees).clone();
    let selected = ryo_language::factory::new(QuietKit, dependencies, move |observer: QuietKit| {
        TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_provider_fixtures::cells(observer),
            source: wiring::source(observer),
            diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                observer,
                words.clone(),
                ryo_provider_fixtures::cells(observer),
            ),
            relations: wiring::target_roles(observer),
        }
    });
    crate::factory::new(
        selected,
        dictionaries,
        ryo_provider_fixtures::cells(kit),
        ryo_provider_fixtures::catalog(kit),
        ryo_provider_fixtures::description(kit),
        &ryo_language::walk::concepts::registrar::factory::new(
            ryo_language::author::concepts::token_words::factory::new(wiring::table(kit), kit),
            trees,
            kit,
        ),
    )
}

/// The `walk` use case over the language's real `cssparser` adapter.
#[must_use = "builds the concrete CSS walk for crate unit tests"]
pub(crate) fn walk() -> impl WalkProviderServicePort<Instruments = QuietKit> {
    worker(QuietKit, QuietKit)
}

/// A caller that selects a single file outside the native extension set.
struct SelectedFile;

impl LanguageServicePort for SelectedFile {
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if path.as_ref() == "selected.probe" {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }
}

/// Keep the production walk's parser, file views and instruments while replacing recognition.
pub(crate) fn selected_walk() -> impl WalkProviderServicePort<Instruments = QuietKit> {
    let words = ryo_provider_fixtures::dictionaries(QuietKit);
    let lookup = FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone();
    crate::inbound::use_cases::walk::factory::new(
        QuietKit,
        WalkParts {
            roles: TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_provider_fixtures::cells(QuietKit),
                source: wiring::source(QuietKit),
                diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                    QuietKit,
                    words.clone(),
                    ryo_provider_fixtures::cells(QuietKit),
                ),
                relations: wiring::target_roles(QuietKit),
            },
            constructors: (
                crate::outbound::syntax::adapters::cssparser::factory::new,
                |_| SelectedFile,
                crate::domain::syntax::factory::new,
                crate::inbound::use_cases::walk::readers::fills::factory::new,
                crate::domain::file_view::factory::new,
                crate::domain::nodes::factory::new,
                crate::domain::tokens::factory::new,
                crate::domain::walked_targets::factory::new,
                crate::domain::buffers::factory::new,
                crate::factory::build_readers,
            ),
        },
    )
}

/// Select a real worker with a separate kit for tree storage.
pub(crate) fn worker<I>(kit: I, storage: I) -> impl WalkProviderServicePort<Instruments = I>
where
    I: Instruments,
{
    let words = ryo_provider_fixtures::dictionaries(kit.clone());
    let lookup = FileTrees::lookup(&ryo_provider_fixtures::trees(storage)).clone();
    let selected = move |observer: I| TextRoles {
        dictionaries: words.clone(),
        lookup: lookup.clone(),
        cells: ryo_provider_fixtures::cells(observer.clone()),
        source: wiring::source(observer.clone()),
        diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
            observer.clone(),
            words.clone(),
            ryo_provider_fixtures::cells(observer.clone()),
        ),
        relations: wiring::target_roles(observer),
    };
    WalkFactoryServicePort::worker(&crate::factory::build_walk(kit, selected))
}
/// The same parser used by the production worker.
pub(crate) fn syntax() -> impl SyntaxOutboundPort<QuietKit, Scratch = ParserScratch> {
    let view = view(QuietKit, ryo_provider_fixtures::dictionaries(QuietKit));
    let tokens = crate::domain::tokens::factory::new(QuietKit);
    let targets = targets(QuietKit, view.clone(), tokens.clone());
    crate::outbound::syntax::adapters::cssparser::factory::new(
        QuietKit,
        wiring::source(QuietKit),
        view,
        targets,
        tokens,
    )
}

/// Bind the vocabulary and tree reader used by CSS fixtures.
pub(crate) fn grammar<I>(kit: I) -> impl SyntaxServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
{
    let trees = ryo_provider_fixtures::trees(kit.clone());
    crate::domain::syntax::factory::new(
        kit.clone(),
        ryo_provider_fixtures::cells(kit),
        FileTrees::lookup(&trees).clone(),
    )
}

/// Bind the production file view to the fixture grammar.
pub(crate) fn view<I>(
    kit: I,
    dictionaries: impl Dictionaries<Instruments = I>,
) -> impl FileViewServicePort<Instruments = I> + Clone
where
    I: Instruments,
{
    crate::domain::file_view::factory::new(
        kit.clone(),
        dictionaries,
        grammar(kit),
        SyntaxServicePort::node,
    )
}

/// Bind the fixture's link resolver and unbound symbol policy.
pub(crate) fn targets<I>(
    kit: I,
    view: impl FileViewServicePort<Instruments = I> + Clone,
    tokens: impl TokensServicePort + Clone,
) -> impl WalkedTargetsServicePort<I> + Clone
where
    I: Instruments,
{
    let roles = wiring::target_roles(kit.clone());
    crate::domain::walked_targets::factory::new(
        kit.clone(),
        crate::domain::nodes::factory::new(kit),
        tokens,
        view,
        roles.targets,
        roles.unknown_symbol,
    )
}
