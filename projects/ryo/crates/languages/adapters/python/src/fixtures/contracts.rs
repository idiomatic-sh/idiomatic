//! Python contract fixtures use the same walk and project builders as both registration paths.

use super::contract::QuietKit;
use crate::outbound::brace_format::interface::BraceFormatPort;
use crate::outbound::format_syntax::interface::FormatSyntaxPort;
use crate::outbound::literal_expression::interface::LiteralExpressionPort;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::settings::parser_settings::value::PythonParserSettings;
use crate::types::{ProviderCells as _, PythonSemantics};
use ryo_language::project::interface::ProjectUseCase;

/// Walk Python with default parser settings and a quiet worker.
#[must_use = "caller walks Python files through this use case"]
pub(crate) fn walk() -> crate::ProviderWalk<
    QuietKit,
    impl SyntaxPort<QuietKit>,
    impl NotesPort,
    impl BraceFormatPort,
    impl FormatSyntaxPort,
    impl LiteralExpressionPort,
    impl crate::domain::keyed_rows::interface::KeyedRows + Send + Sync,
    impl crate::domain::string_annotations::interface::StringAnnotations + Send + Sync,
    <PythonSemantics as crate::types::SemanticProvider<QuietKit>>::Names,
    impl crate::domain::indent_region::interface::IndentRegion + Send + Sync,
> {
    crate::build_walk(
        PythonParserSettings::default(),
        QuietKit,
        crate::model_names(&QuietKit),
        ryo_language::DiagnosticRowsService::new(PythonSemantics::CELLS, QuietKit),
    )
}

/// Resolve projects with the five registered manifest adapters.
#[must_use = "caller resolves Python project manifests through this use case"]
pub(crate) fn project() -> impl ProjectUseCase<Derived = crate::domain::links::types::Linked> {
    crate::build_project(QuietKit)
}
