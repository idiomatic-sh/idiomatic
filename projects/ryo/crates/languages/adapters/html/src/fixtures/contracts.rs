//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::HtmlWalk;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::factory::swc_html_parser;
use crate::outbound::syntax::interface::SyntaxPort;

/// The `walk` use case over the language's real syntax adapter.
#[must_use = "returns the HTML walk use case wired with the real SWC adapter"]
pub(crate) fn walk() -> HtmlWalk<WalkPorts<impl SyntaxPort, QuietKit>> {
    HtmlWalk {
        ports: WalkPorts {
            language: crate::domain::language::service::LanguageService::new(QuietKit),
            views: FileViewService.opener(QuietKit),
            syntax: swc_html_parser(QuietKit),
            instruments: QuietKit,
        },
    }
}

/// The `project` use case for HTML.
#[must_use = "returns the HTML project contract instance"]
pub(crate) const fn project() -> ProjectContract<QuietKit> {
    ProjectContract::new(QuietKit)
}
