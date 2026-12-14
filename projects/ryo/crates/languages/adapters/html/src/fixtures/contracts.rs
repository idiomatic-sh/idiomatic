//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::bases::{interface::Bases as _, service::BasesService};
use crate::domain::file_view::types::HtmlScratch;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::adapters::swc_html_parser;
use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// Use the production factory with quiet instruments for policy and reader checks.
pub(crate) fn linked()
-> Result<ryo_language::LanguageConnection<QuietKit>, ryo_language::FixedNamesError> {
    let kit = QuietKit;
    let dependencies = ryo_language::ProjectDependencies {
        files: ryo_language::author::concepts::files::factory::new(kit),
        context: ryo_language::author::concepts::project_context::factory::new(kit),
    };
    let dictionaries = ryo_language::DictionaryFactory::new(kit);
    crate::factory::new(
        kit,
        dependencies,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService),
    )
}

/// The `walk` use case over the language's real syntax adapter.
#[must_use = "returns the HTML walk use case wired with the real SWC adapter"]
pub(crate) fn walk() -> impl ryo_language::walk::interface::WalkProviderServicePort<
    Instruments = QuietKit,
    Scratch = HtmlScratch,
> {
    crate::factory::build_worker(QuietKit, crate::domain::language::factory::new(QuietKit))
}

/// The `project` use case for HTML.
#[must_use = "returns the HTML project contract instance"]
pub(crate) fn project() -> impl ryo_language::project::interface::ProjectUseCase {
    crate::factory::build_project(
        QuietKit,
        ryo_language::ProjectDependencies {
            files: ryo_language::author::concepts::files::factory::new(QuietKit),
            context: ryo_language::author::concepts::project_context::factory::new(QuietKit),
        },
    )
}

/// Real parser with both document and token readers bound to the quiet fixture kit.
pub(crate) fn syntax() -> impl SyntaxOutboundPort {
    swc_html_parser::factory::new(
        QuietKit,
        BasesService.reader(QuietKit),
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
pub(crate) fn selected_walk() -> impl ryo_language::walk::interface::WalkProviderServicePort {
    crate::factory::build_worker(QuietKit, SelectedFile)
}
