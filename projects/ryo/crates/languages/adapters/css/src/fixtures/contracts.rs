//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::file_view::types::{CssScratch, ParserScratch};
use crate::fixtures::contract::QuietKit;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::walk::interface::SyntaxOutboundPort;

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

/// The `walk` use case over the language's real `cssparser` adapter.
#[must_use = "builds the concrete CSS walk for crate unit tests"]
pub(crate) fn walk() -> impl ryo_language::walk::interface::WalkProviderServicePort<
    Instruments = QuietKit,
    Scratch = CssScratch,
> {
    crate::factory::build_worker(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        crate::domain::language::factory::new(QuietKit),
        grammar(QuietKit),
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
        grammar(QuietKit),
    )
}

/// The same parser used by the production worker.
pub(crate) fn syntax() -> impl SyntaxOutboundPort<QuietKit, Scratch = ParserScratch> {
    let view = view(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
    );
    let targets = crate::factory::build_targets(QuietKit, view.clone());
    crate::factory::build_syntax(QuietKit, view, targets)
}

/// Bind the vocabulary and tree reader used by CSS fixtures.
pub(crate) fn grammar<I>(
    kit: I,
) -> impl ryo_language::walk::interface::SyntaxServicePort + Clone + Send + Sync + 'static
where
    I: ryo_language::Instruments,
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
    I: ryo_language::Instruments,
{
    crate::factory::build_view(kit.clone(), dictionaries, grammar(kit))
}
