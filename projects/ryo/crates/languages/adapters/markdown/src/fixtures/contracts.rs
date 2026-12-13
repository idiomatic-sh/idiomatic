//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::MarkdownWalk;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::factory::pulldown_cmark;
use crate::outbound::syntax::interface::SyntaxPort;

/// The `walk` use case over the language's real `pulldown_cmark` adapter.
#[must_use = "builds the concrete Markdown walk for crate unit tests"]
pub(crate) fn walk() -> MarkdownWalk<
    WalkPorts<impl SyntaxPort<QuietKit>, QuietKit>,
    QuietKit,
    ryo_language::FillService<QuietKit, ryo_language::CatalogService>,
> {
    MarkdownWalk {
        fills: ryo_language::FillService::new(ryo_language::CatalogService, QuietKit),
        views: FileViewService.opener(QuietKit),
        ports: WalkPorts {
            language: crate::domain::language::service::LanguageService::new(QuietKit),
            syntax: pulldown_cmark(QuietKit),
            instruments: QuietKit,
        },
    }
}

/// The `project` use case for crate unit tests.
#[must_use = "builds the concrete Markdown project reader for crate unit tests"]
pub(crate) const fn project() -> ProjectContract<QuietKit> {
    ProjectContract::new(QuietKit)
}
