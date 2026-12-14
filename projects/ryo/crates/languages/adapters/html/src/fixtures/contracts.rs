//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::bases::{interface::Bases as _, service::BasesService};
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
pub(crate) fn walk() -> HtmlWalk<WalkPorts<impl SyntaxPort, QuietKit>, QuietKit> {
    HtmlWalk {
        views: FileViewService.opener(QuietKit),
        ports: WalkPorts {
            language: crate::domain::language::service::LanguageService::new(QuietKit),
            syntax: syntax(),
            instruments: QuietKit,
        },
    }
}

/// The `project` use case for HTML.
#[must_use = "returns the HTML project contract instance"]
pub(crate) fn project() -> ProjectContract<QuietKit, impl ryo_language::Files + Send + Sync> {
    ProjectContract::new(
        QuietKit,
        ryo_language::author::concepts::files::factory::new(QuietKit),
    )
}

/// Real parser with both document and token readers bound to the quiet fixture kit.
pub(crate) fn syntax() -> impl SyntaxPort {
    swc_html_parser(
        QuietKit,
        BasesService.reader(QuietKit),
        ryo_language::SourceTextService::owned(QuietKit),
    )
}
