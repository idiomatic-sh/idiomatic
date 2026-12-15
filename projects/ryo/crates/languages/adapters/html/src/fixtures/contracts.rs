//! The contracts of the language over its own ports, for this crate's unit tests.
use crate::domain::file_view::types::HtmlScratch;
use crate::fixtures::contract::QuietKit;
use ryo_language::author::concepts::targets::service::TargetResolutionService;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::walk::interface::{
    LanguageServicePort, SyntaxOutboundPort, WalkProviderServicePort,
};
use ryo_language::{
    BaseRoles, CellsService, DiagnosticRowsService, FileTrees, FixedNamesError, Instruments,
    LanguageConnection, OrdinaryRegistration, ProjectDependencies, ProjectInputsServicePort as _,
    Recognition, SourcePath, SourceTextService, SymbolTableService, TargetsService, TextRoles,
    WalkFactoryServicePort, WalkParts, WalkSelection,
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
            relations: BaseRoles {
                links: TargetsService,
                base: TargetResolutionService::owned(observer),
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

/// The `walk` use case over the language's real syntax adapter.
#[must_use = "returns the HTML walk use case wired with the real SWC adapter"]
pub(crate) fn walk() -> impl WalkProviderServicePort<Instruments = QuietKit, Scratch = HtmlScratch>
{
    worker(QuietKit, QuietKit)
}

/// The `project` use case for HTML.
#[must_use = "returns the HTML project contract instance"]
pub(crate) fn project() -> impl ProjectUseCase {
    crate::factory::build_project(
        QuietKit,
        ProjectDependencies {
            files: ryo_language::factory::new(QuietKit).files(),
            context: ryo_language::factory::new(QuietKit).context(),
        },
    )
}

/// Real parser with both document and token readers bound to the quiet fixture kit.
pub(crate) fn syntax() -> impl SyntaxOutboundPort<QuietKit, Scratch = ()> {
    crate::outbound::syntax::adapters::swc_html_parser::factory::new(
        QuietKit,
        crate::domain::bases::factory::new(
            QuietKit,
            TargetsService,
            TargetResolutionService::owned(QuietKit),
        ),
        SourceTextService::owned(QuietKit),
    )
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
-> impl WalkProviderServicePort<Instruments = QuietKit, Scratch = HtmlScratch> {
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
                relations: BaseRoles {
                    links: TargetsService,
                    base: TargetResolutionService::owned(QuietKit),
                },
            },
            constructors: (
                crate::outbound::syntax::adapters::swc_html_parser::factory::new,
                |_| SelectedFile,
                crate::domain::syntax::factory::new,
                crate::inbound::use_cases::walk::readers::fills::factory::new,
                crate::domain::file_view::factory::new,
                crate::domain::bases::factory::new,
                crate::factory::build_readers,
            ),
        },
    )
}

/// Select a real worker with a separate kit for tree storage.
pub(crate) fn worker<I>(
    kit: I,
    storage: I,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = HtmlScratch>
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
            diagnostics: DiagnosticRowsService::new(observer.clone(), words.clone()),
            relations: BaseRoles {
                links: TargetsService,
                base: TargetResolutionService::owned(observer),
            },
        },
    })
    .registration();
    WalkFactoryServicePort::worker(&crate::factory::build_walk(kit, selected))
}
