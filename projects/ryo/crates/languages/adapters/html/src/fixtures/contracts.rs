//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::bases::{interface::Bases as _, service::BasesService};
use crate::domain::file_view::types::HtmlWalk;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::adapters::swc_html_parser;
use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// Use the production factory with quiet instruments for policy and reader checks.
pub(crate) fn linked()
-> Result<ryo_language::LanguageConnection<QuietKit>, ryo_language::FixedNamesError> {
    let kit = QuietKit;
    let dependencies = ryo_language::author::concepts::files::factory::new(kit);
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
pub(crate) fn walk() -> HtmlWalk<
    WalkPorts<
        impl SyntaxOutboundPort,
        QuietKit,
        impl ryo_language::walk::interface::LanguageServicePort,
    >,
    QuietKit,
    impl crate::inbound::use_cases::walk::service::RelationReaders<QuietKit>,
> {
    crate::factory::build_worker(QuietKit, crate::domain::language::factory::new(QuietKit))
}

/// The `project` use case for HTML.
#[must_use = "returns the HTML project contract instance"]
pub(crate) fn project() -> ProjectContract<QuietKit, impl ryo_language::Files + Send + Sync> {
    crate::factory::build_project(
        QuietKit,
        ryo_language::author::concepts::files::factory::new(QuietKit),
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
