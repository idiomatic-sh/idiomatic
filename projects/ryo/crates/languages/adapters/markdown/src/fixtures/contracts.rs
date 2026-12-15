//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::file_view::types::MarkdownScratch;
use crate::fixtures::contract::QuietKit;
use ryo_language::ProjectInputsServicePort as _;

/// Use the production factory with quiet instruments for policy and reader checks.
pub(crate) fn linked() -> Result<ryo_language::LanguageConnection, ryo_language::FixedNamesError> {
    let kit = QuietKit;
    let dependencies = ryo_language::ProjectDependencies {
        files: ryo_language::factory::new(kit).files(),
        context: ryo_language::factory::new(kit).context(),
    };
    let dictionaries = ryo_language::testing::dictionaries::factory::new(kit);
    crate::factory::new(
        kit,
        dependencies,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration(
            ryo_language::SymbolTableService,
            ryo_language::testing::trees::factory::new(kit),
        ),
    )
}

/// The `walk` use case over the language's real `pulldown_cmark` adapter.
#[must_use = "builds the concrete Markdown walk for crate unit tests"]
pub(crate) fn walk() -> impl ryo_language::walk::interface::WalkProviderServicePort<
    Instruments = QuietKit,
    Scratch = MarkdownScratch,
> {
    crate::factory::build_worker(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        crate::domain::language::factory::new(QuietKit),
        crate::factory::build_view(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
        ),
    )
}

/// The `project` use case for crate unit tests.
#[must_use = "builds the concrete Markdown project reader for crate unit tests"]
pub(crate) fn project() -> impl ryo_language::project::interface::ProjectUseCase {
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
pub(crate) fn selected_walk() -> impl ryo_language::walk::interface::WalkProviderServicePort {
    crate::factory::build_worker(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        SelectedFile,
        crate::factory::build_view(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
        ),
    )
}

/// Parse a complete Markdown file using the provider's syntax adapter and token store.
pub(crate) fn parse<I>(
    kit: I,
    source: &[u8],
) -> (
    impl ryo_language::TreeRead,
    crate::domain::file_view::types::Decodings,
)
where
    I: ryo_language::Instruments,
{
    use crate::outbound::syntax::fixtures::contract::read;
    let mut tree =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(kit.clone()));
    let mut scratch = MarkdownScratch::default();
    let sink = ryo_language::TreeRead::writer(&mut tree, ryo_language::Count::from(64_usize));
    let adapter = crate::factory::build_syntax(
        kit.clone(),
        crate::factory::build_view(
            kit.clone(),
            ryo_language::testing::dictionaries::factory::new(kit),
        ),
    );
    read(&adapter, source, sink, &mut scratch.parser);
    let _table = ryo_language::TreeRead::finished(sink).as_ref();
    (tree, scratch.parser.decodings)
}
