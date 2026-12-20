//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::links::types::Linked;
use crate::domain::string_token::interface::StringTokenServicePort;
use crate::fixtures::contract::QuietKit;
use crate::lib_test::wiring;
use crate::types::GoStringReaders;
use crate::types::ReaderKits;
use ryo_language::Instruments;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FactsServicePort;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::Recognition;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::concepts::provider::interface::ProviderServicePort;
use ryo_language::project::concepts::provider::types::NoPerFileReader as NoPerFileProject;
use ryo_language::project::interface::ProjectServicePort;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::bound_walk::types::WalkParts;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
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
            relations: ryo_provider_fixtures::terms(observer),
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

/// The `walk` use case over the language's real syntax and notes adapters.
#[must_use = "builds the concrete Go walk for crate unit tests"]
pub(crate) fn walk() -> impl WalkProviderServicePort<Instruments = QuietKit> {
    walk_with(QuietKit)
}

/// Bind the worker recorder to the production Go walk.
pub(crate) fn walk_with<I>(worker: I) -> impl WalkProviderServicePort<Instruments = I>
where
    I: Instruments,
{
    self::worker(worker.clone(), worker)
}

/// The `project` use case over the language's real outbound adapters.
#[must_use = "builds the concrete Go project reader for crate unit tests"]
pub(crate) fn project() -> impl ProviderServicePort<Derived = Linked, PerFile = NoPerFileProject> {
    crate::factory::build_project(
        QuietKit,
        ProjectDependencies {
            files: ryo_language::author::concepts::files::factory::new(QuietKit),
            context: ryo_language::author::concepts::project_context::factory::new(QuietKit),
        },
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
pub(crate) fn selected_walk() -> impl WalkProviderServicePort<Instruments = QuietKit> {
    selected(
        |_| SelectedFile,
        crate::domain::string_token::factory::new,
        QuietKit,
    )
}

/// Bind the production name reader for isolated domain contracts.
pub(crate) fn names() -> impl GoNamesServicePort + Clone + Send + Sync + 'static {
    crate::domain::go_names::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        ryo_provider_fixtures::terms(QuietKit),
        crate::domain::string_token::factory::new(QuietKit),
        crate::domain::literals::factory::new(QuietKit),
        crate::domain::scope_lookup::factory::new(QuietKit, ryo_provider_fixtures::cells(QuietKit)),
    )
}

/// Select a real worker with a separate kit for tree storage.
pub(crate) fn worker<I>(kit: I, storage: I) -> impl WalkProviderServicePort<Instruments = I>
where
    I: Instruments,
{
    let words = ryo_provider_fixtures::dictionaries(kit.clone());
    let lookup = FileTrees::lookup(&ryo_provider_fixtures::trees(storage)).clone();
    let selected = ryo_language::factory::new(
        kit.clone(),
        || ProjectDependencies {
            files: ryo_language::author::concepts::files::factory::new(QuietKit),
            context: ryo_language::author::concepts::project_context::factory::new(QuietKit),
        },
        move |observer: I| TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_provider_fixtures::cells(observer.clone()),
            source: wiring::source(observer.clone()),
            diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                observer.clone(),
                words.clone(),
                ryo_provider_fixtures::cells(observer.clone()),
            ),
            relations: ryo_provider_fixtures::terms(observer.clone()),
        },
    );
    WalkFactoryServicePort::worker(&crate::factory::build_walk(
        kit,
        ProjectServicePort::into_worker(selected).worker,
    ))
}

/// Run the real Go binding with a substituted classifier, token decoder, or projection clock.
pub(crate) fn selected<L, T>(
    language: impl FnOnce(QuietKit) -> L,
    tokens: impl FnOnce(QuietKit) -> T,
    projection: impl Instruments,
) -> impl WalkProviderServicePort<Instruments = QuietKit>
where
    L: LanguageServicePort + Send + Sync + 'static,
    T: StringTokenServicePort + Clone + Send + Sync + 'static,
{
    let trees = ryo_provider_fixtures::trees(QuietKit);
    let words = ryo_provider_fixtures::dictionaries(QuietKit);
    crate::inbound::use_cases::walk::factory::new(
        QuietKit,
        WalkParts {
            roles: TextRoles {
                dictionaries: words.clone(),
                lookup: FileTrees::lookup(&trees).clone(),
                cells: ryo_provider_fixtures::cells(QuietKit),
                source: wiring::source(QuietKit),
                diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                    QuietKit,
                    words,
                    ryo_provider_fixtures::cells(QuietKit),
                ),
                relations: ryo_provider_fixtures::terms(QuietKit),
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
                crate::domain::buffers::factory::new,
                move |ReaderKits { worker: kit, .. },
                      dictionary,
                      selected_tokens: GoStringReaders<'_, T, _>,
                      terms,
                      views,
                      traversal,
                      diagnostics| {
                    crate::factory::build_readers(
                        ReaderKits {
                            worker: kit,
                            projection,
                        },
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

/// Bind the selected facts service to one worker.
pub(crate) fn bind<'a, W, F>(factory: &'a F, worker: &'a W) -> F::Session<'a, W>
where
    W: FillersServicePort,
    F: FactsServicePort<W::Instruments>,
{
    F::Session::from((factory, worker))
}
