//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::file_view::types::HtmlScratch;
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
            relations:ryo_language::BaseRoles{ links:ryo_language::TargetsService,base:ryo_language::author::concepts::targets::service::TargetResolutionService::owned(observer)},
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

/// The `walk` use case over the language's real syntax adapter.
#[must_use = "returns the HTML walk use case wired with the real SWC adapter"]
pub(crate) fn walk() -> impl ryo_language::walk::interface::WalkProviderServicePort<
    Instruments = QuietKit,
    Scratch = HtmlScratch,
> {
    worker(QuietKit, QuietKit)
}

/// The `project` use case for HTML.
#[must_use = "returns the HTML project contract instance"]
pub(crate) fn project() -> impl ryo_language::project::interface::ProjectUseCase {
    crate::factory::build_project(
        QuietKit,
        ryo_language::ProjectDependencies {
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
            ryo_language::TargetsService,
            ryo_language::author::concepts::targets::service::TargetResolutionService::owned(
                QuietKit,
            ),
        ),
        ryo_language::SourceTextService::owned(QuietKit),
    )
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
    Scratch = HtmlScratch,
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
                relations:ryo_language::BaseRoles{ links:ryo_language::TargetsService,base:ryo_language::author::concepts::targets::service::TargetResolutionService::owned(QuietKit)},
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
) -> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = I, Scratch = HtmlScratch>
where
    I: ryo_language::Instruments,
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
            diagnostics: ryo_language::DiagnosticRowsService::new(observer.clone(), words.clone()),
            relations:ryo_language::BaseRoles{ links:ryo_language::TargetsService,base:ryo_language::author::concepts::targets::service::TargetResolutionService::owned(observer)},
        },
    })
    .registration();
    ryo_language::WalkFactoryServicePort::worker(&crate::factory::build_walk(kit, selected))
}
