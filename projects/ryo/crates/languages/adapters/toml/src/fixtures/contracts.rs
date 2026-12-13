//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TomlWalk;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::factory::toml_parser;
use crate::outbound::syntax::interface::SyntaxPort;

/// The `walk` use case over the language's real `toml_parser` syntax adapter.
#[must_use = "builds the concrete TOML walk for crate unit tests"]
pub(crate) fn walk() -> TomlWalk<
    WalkPorts<impl SyntaxPort<QuietKit>, QuietKit>,
    QuietKit,
    ryo_language::FillService<QuietKit, ryo_language::CatalogService>,
> {
    TomlWalk {
        fills: ryo_language::FillService::new(ryo_language::CatalogService, QuietKit),
        views: FileViewService.opener(QuietKit),
        ports: WalkPorts {
            language: crate::domain::language::service::LanguageService::new(QuietKit),
            syntax: toml_parser(QuietKit),
            instruments: QuietKit,
        },
    }
}
