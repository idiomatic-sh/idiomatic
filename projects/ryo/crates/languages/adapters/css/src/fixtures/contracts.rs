//! The contracts of the language over its own ports, for this crate's unit tests.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{CssScratch, ParserScratch};
use crate::domain::tokens::interface::TokensServicePort;
use crate::domain::walked_targets::interface::WalkedTargetsServicePort;
use crate::fixtures::contract::QuietKit;
use ryo_language::walk::interface::{
    LanguageServicePort, SyntaxOutboundPort, SyntaxServicePort, WalkProviderServicePort,
};
use ryo_language::{
    CellsService, DiagnosticRowsService, Dictionaries, FileTrees, FixedNamesError, Instruments,
    LanguageConnection, OrdinaryRegistration, ProjectDependencies, ProjectInputsServicePort as _,
    Recognition, SourcePath, SourceTextService, SymbolTableService, TargetRoles, TargetsService,
    Terms, TermsService, TextRoles, WalkFactoryServicePort, WalkParts, WalkSelection,
};

/// Use the production factory with quiet instruments for policy and reader checks.
pub(crate) fn linked() -> Result<LanguageConnection, FixedNamesError> {
    let kit = QuietKit;
    let dependencies = || ProjectDependencies {
        files: ryo_language::factory::new(kit).files(),
        context: ryo_language::factory::new(kit).context(),
    };
    let dictionaries = ryo_language::testing::dictionaries::factory::new(kit);
    let trees = ryo_language::testing::trees::factory::new(QuietKit);
    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(&trees).clone();
    let selected = ryo_language::factory::new(WalkSelection {
        instruments: QuietKit,
        project: dependencies,
        worker: move |observer: QuietKit| TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: CellsService,
            source: SourceTextService::owned(observer),
            diagnostics: DiagnosticRowsService::new(observer, words.clone()),
            relations: TargetRoles {
                targets: TargetsService,
                unknown_symbol: |reason| Terms::unknown_symbol(&TermsService, reason),
            },
        },
    })
    .registration();
    crate::factory::new(
        kit,
        selected,
        dictionaries,
        &mut OrdinaryRegistration(SymbolTableService, trees),
    )
}

/// The `walk` use case over the language's real `cssparser` adapter.
#[must_use = "builds the concrete CSS walk for crate unit tests"]
pub(crate) fn walk() -> impl WalkProviderServicePort<Instruments = QuietKit, Scratch = CssScratch> {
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
pub(crate) fn selected_walk()
-> impl WalkProviderServicePort<Instruments = QuietKit, Scratch = CssScratch> {
    let words = ryo_language::testing::dictionaries::factory::new(QuietKit);
    let lookup = FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit)).clone();
    crate::inbound::use_cases::walk::factory::new(
        QuietKit,
        WalkParts {
            roles: TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: CellsService,
                source: SourceTextService::owned(QuietKit),
                diagnostics: DiagnosticRowsService::new(QuietKit, words.clone()),
                relations: TargetRoles {
                    targets: TargetsService,
                    unknown_symbol: |reason| Terms::unknown_symbol(&TermsService, reason),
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
) -> impl WalkProviderServicePort<Instruments = I, Scratch = CssScratch>
where
    I: Instruments,
{
    let words = ryo_language::testing::dictionaries::factory::new(kit.clone());
    let lookup = FileTrees::lookup(&ryo_language::testing::trees::factory::new(storage)).clone();
    let selected = ryo_language::factory::new(WalkSelection {
        instruments: kit.clone(),
        project: (),
        worker: move |observer: I| TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: CellsService,
            source: SourceTextService::owned(observer.clone()),
            diagnostics: DiagnosticRowsService::new(observer, words.clone()),
            relations: TargetRoles {
                targets: TargetsService,
                unknown_symbol: |reason| Terms::unknown_symbol(&TermsService, reason),
            },
        },
    })
    .registration();
    WalkFactoryServicePort::worker(&crate::factory::build_walk(kit, selected))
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
        SourceTextService::owned(QuietKit),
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
    let trees = ryo_language::testing::trees::factory::new(kit.clone());
    crate::domain::syntax::factory::new(kit, CellsService, FileTrees::lookup(&trees).clone())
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
    crate::domain::walked_targets::factory::new(
        kit.clone(),
        crate::domain::nodes::factory::new(kit),
        tokens,
        view,
        TargetsService,
        |reason| Terms::unknown_symbol(&TermsService, reason),
    )
}
