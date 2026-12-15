//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::links::types::Linked;
use crate::fixtures::contract::QuietKit;
use ryo_language::ProjectInputsServicePort as _;

use ryo_language::project::interface::ProjectUseCase;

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
            relations: ryo_language::TermsService,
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

/// The `walk` use case over the language's real syntax and notes adapters.
#[must_use = "builds the concrete Go walk for crate unit tests"]
pub(crate) fn walk()
-> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = QuietKit> {
    walk_with(QuietKit)
}

/// Bind the worker recorder to the production Go walk.
pub(crate) fn walk_with<I>(
    worker: I,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    self::worker(worker.clone(), worker)
}

/// The `project` use case over the language's real outbound adapters.
#[must_use = "builds the concrete Go project reader for crate unit tests"]
pub(crate) fn project()
-> impl ProjectUseCase<Derived = Linked, PerFile = ryo_language::NoPerFileProject> {
    crate::factory::build_project(
        QuietKit,
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(QuietKit).files(),
            context: ryo_language::factory::new(QuietKit).context(),
        },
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
pub(crate) fn selected_walk()
-> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = QuietKit> {
    selected(
        |_| SelectedFile,
        crate::domain::string_token::factory::new,
        QuietKit,
    )
}

/// Bind the production name reader for isolated domain contracts.
pub(crate) fn names()
-> impl crate::domain::go_names::interface::GoNamesServicePort + Clone + Send + Sync + 'static {
    crate::domain::go_names::factory::new(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        ryo_language::TermsService,
        crate::domain::string_token::factory::new(QuietKit),
        crate::domain::literals::factory::new(QuietKit),
        crate::domain::scope_lookup::factory::new(QuietKit),
    )
}

/// Select a real worker with a separate kit for tree storage.
pub(crate) fn worker<I>(
    kit: I,
    storage: I,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>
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
            diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
            relations: ryo_language::TermsService,
        },
    })
    .registration();
    ryo_language::WalkFactoryServicePort::worker(&crate::factory::build_walk(kit, selected))
}

/// Run the real Go binding with a substituted classifier, token decoder, or projection clock.
pub(crate) fn selected<L, T>(
    language: impl FnOnce(QuietKit) -> L,
    tokens: impl FnOnce(QuietKit) -> T,
    projection: impl ryo_language::Instruments,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = QuietKit>
where
    L: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    T: crate::domain::string_token::interface::StringTokenServicePort
        + Clone
        + Send
        + Sync
        + 'static,
{
    let trees = ryo_language::testing::trees::factory::new(QuietKit);
    let words = ryo_language::testing::dictionaries::factory::new(QuietKit);
    crate::inbound::use_cases::walk::factory::new(
        QuietKit,
        ryo_language::WalkParts {
            roles: ryo_language::TextRoles {
                dictionaries: words.clone(),
                lookup: ryo_language::FileTrees::lookup(&trees).clone(),
                cells: ryo_language::CellsService,
                source: ryo_language::SourceTextService::owned(QuietKit),
                diagnostics: ryo_language::DiagnosticRowsService::new(QuietKit, words),
                relations: ryo_language::TermsService,
            },
            constructors: (
                crate::outbound::syntax::adapters::tree_sitter_go::factory::new,
                language,
                crate::domain::syntax::factory::new,
                crate::inbound::use_cases::walk::readers::fills::factory::new,
                crate::outbound::notes::adapters::postcard::factory::new,
                tokens,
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
                move |(kit, _),
                      dictionary,
                      selected_tokens: crate::types::GoStringReaders<'_, T, _>,
                      terms,
                      views,
                      traversal,
                      diagnostics| {
                    crate::factory::build_readers(
                        (kit, projection),
                        dictionary,
                        selected_tokens,
                        terms,
                        views,
                        traversal,
                        diagnostics,
                    )
                },
            ),
        },
    )
}
