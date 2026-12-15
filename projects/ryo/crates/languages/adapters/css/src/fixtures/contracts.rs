//! The contracts of the language over its own ports, for this crate's unit tests.
use crate::domain::tokens::interface::TokensServicePort;
use ryo_language::Instruments;

use crate::domain::file_view::types::{CssScratch, ParserScratch};
use crate::fixtures::contract::QuietKit;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::walk::interface::SyntaxOutboundPort;

/// Use the production factory with quiet instruments for policy and reader checks.
pub(crate) fn linked() -> Result<ryo_language::LanguageConnection, ryo_language::FixedNamesError> {
    let kit = QuietKit;
    let dependencies = || ryo_language::ProjectDependencies {
        files: ryo_language::factory::new(kit).files(),
        context: ryo_language::factory::new(kit).context(),
    };
    let dictionaries = ryo_language::testing::dictionaries::factory::new(kit);
    let trees = ryo_language::testing::trees::factory::new(QuietKit);
    let words = dictionaries.clone();
    let lookup = ryo_language::FileTrees::lookup(&trees).clone();
    let selected = ryo_language::factory::new(ryo_language::WalkSelection {
        instruments: QuietKit,
        project: dependencies,
        worker: move |observer: QuietKit| ryo_language::TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_language::CellsService,
            source: ryo_language::SourceTextService::owned(observer),
            diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
            relations: ryo_language::TargetRoles {
                targets: ryo_language::TargetsService,
                unknown_symbol: |reason| {
                    ryo_language::Terms::unknown_symbol(&ryo_language::TermsService, reason)
                },
            },
        },
    })
    .registration();
    crate::factory::new(
        kit,
        selected,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService, trees),
    )
}

/// The `walk` use case over the language's real `cssparser` adapter.
#[must_use = "builds the concrete CSS walk for crate unit tests"]
pub(crate) fn walk() -> impl ryo_language::walk::interface::WalkProviderServicePort<
    Instruments = QuietKit,
    Scratch = CssScratch,
> {
    worker(QuietKit, QuietKit)
}

/// A caller that selects a single file outside the native extension set.
struct SelectedFile;

impl ryo_language::walk::interface::LanguageServicePort for SelectedFile {
    fn recognizes(&self, path: ryo_language::SourcePath<'_>) -> ryo_language::Recognition {
        if path.as_ref() == "selected.probe" {
            ryo_language::Recognition::Reads
        } else {
            ryo_language::Recognition::Declines
        }
    }
}

/// Keep the production walk's parser, file views and instruments while replacing recognition.
pub(crate) fn selected_walk() -> impl ryo_language::walk::interface::WalkProviderServicePort<
    Instruments = QuietKit,
    Scratch = CssScratch,
> {
    let words = ryo_language::testing::dictionaries::factory::new(QuietKit);
    let lookup =
        ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit))
            .clone();
    crate::inbound::use_cases::walk::factory::new(
        QuietKit,
        ryo_language::WalkParts {
            roles: ryo_language::TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_language::CellsService,
                source: ryo_language::SourceTextService::owned(QuietKit),
                diagnostics: ryo_language::DiagnosticRowsService::new(QuietKit, words.clone()),
                relations: ryo_language::TargetRoles {
                    targets: ryo_language::TargetsService,
                    unknown_symbol: |reason| {
                        ryo_language::Terms::unknown_symbol(&ryo_language::TermsService, reason)
                    },
                },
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
                crate::factory::build_readers,
            ),
        },
    )
}

/// Select a real worker with a separate kit for tree storage.
pub(crate) fn worker<I>(
    kit: I,
    storage: I,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = I, Scratch = CssScratch>
where
    I: Instruments,
{
    let words = ryo_language::testing::dictionaries::factory::new(kit.clone());
    let lookup =
        ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(storage))
            .clone();
    let selected = ryo_language::factory::new(ryo_language::WalkSelection {
        instruments: kit.clone(),
        project: (),
        worker: move |observer: I| ryo_language::TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_language::CellsService,
            source: ryo_language::SourceTextService::owned(observer.clone()),
            diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
            relations: ryo_language::TargetRoles {
                targets: ryo_language::TargetsService,
                unknown_symbol: |reason| {
                    ryo_language::Terms::unknown_symbol(&ryo_language::TermsService, reason)
                },
            },
        },
    })
    .registration();
    ryo_language::WalkFactoryServicePort::worker(&crate::factory::build_walk(kit, selected))
}
/// The same parser used by the production worker.
pub(crate) fn syntax() -> impl SyntaxOutboundPort<QuietKit, Scratch = ParserScratch> {
    let view = view(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
    );
    let tokens = crate::domain::tokens::factory::new(QuietKit);
    let targets = targets(QuietKit, view.clone(), tokens.clone());
    crate::outbound::syntax::adapters::cssparser::factory::new(
        QuietKit,
        ryo_language::SourceTextService::owned(QuietKit),
        view,
        targets,
        tokens,
    )
}

/// Bind the vocabulary and tree reader used by CSS fixtures.
pub(crate) fn grammar<I>(
    kit: I,
) -> impl ryo_language::walk::interface::SyntaxServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
{
    let trees = ryo_language::testing::trees::factory::new(kit.clone());
    crate::domain::syntax::factory::new(
        kit,
        ryo_language::CellsService,
        ryo_language::FileTrees::lookup(&trees).clone(),
    )
}

/// Bind the production file view to the fixture grammar.
pub(crate) fn view<I>(
    kit: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
) -> impl crate::domain::file_view::interface::FileViewServicePort<Instruments = I> + Clone
where
    I: Instruments,
{
    crate::domain::file_view::factory::new(
        kit.clone(),
        dictionaries,
        grammar(kit),
        ryo_language::walk::interface::SyntaxServicePort::node,
    )
}

/// Bind the fixture's link resolver and unbound symbol policy.
pub(crate) fn targets<I>(
    kit: I,
    view: impl crate::domain::file_view::interface::FileViewServicePort<Instruments = I> + Clone,
    tokens: impl TokensServicePort + Clone,
) -> impl crate::domain::walked_targets::interface::WalkedTargetsServicePort<I> + Clone
where
    I: Instruments,
{
    crate::domain::walked_targets::factory::new(
        kit.clone(),
        crate::domain::nodes::factory::new(kit),
        tokens,
        view,
        ryo_language::TargetsService,
        |reason| ryo_language::Terms::unknown_symbol(&ryo_language::TermsService, reason),
    )
}
