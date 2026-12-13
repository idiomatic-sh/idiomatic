//! The contracts of the JSON language over its own ports, for this crate's unit tests.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::JsonWalk;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::factory::jsonc_parser;
use crate::outbound::syntax::interface::SyntaxPort;

/// The `walk` use case over JSON's real `jsonc_parser` syntax adapter.
#[must_use = "builds the concrete JSON walk for crate unit tests"]
pub(crate) fn walk() -> JsonWalk<WalkPorts<impl SyntaxPort<QuietKit>, QuietKit>, QuietKit> {
    JsonWalk {
        views: FileViewService.opener(QuietKit),
        ports: WalkPorts {
            language: crate::domain::language::service::LanguageService::new(QuietKit),
            model: crate::domain::model::service::ModelService::new(QuietKit),
            syntax: syntax(),
            instruments: QuietKit,
        },
    }
}

/// The `project` use case for JSON.
#[must_use = "builds the concrete JSON project reader for crate unit tests"]
pub(crate) const fn project() -> ProjectContract<QuietKit> {
    ProjectContract::new(QuietKit)
}

/// Real JSON parser with the fixture kit bound to its source reader.
pub(crate) fn syntax() -> impl SyntaxPort<QuietKit> {
    jsonc_parser(QuietKit, ryo_language::SourceTextService::owned(QuietKit))
}
