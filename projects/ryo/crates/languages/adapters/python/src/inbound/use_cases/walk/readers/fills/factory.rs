//! Bind the worker's recorder and its typed relation readers.

use super::interface::{FillsServicePort, RelationReadersServicePort};
use crate::domain::format_syntax::interface::FormatSyntaxServicePort;
use crate::domain::literal_expression_parsing::interface::LiteralExpressionParsingServicePort;
use crate::domain::raw_format::interface::RawFormatServicePort;

/// Construct a single dispatcher for the lifetime of this worker.
pub(crate) fn new<I, R, F, P, L>(
    instruments: I,
    readers: R,
    formats: F,
    raw_fields: P,
    literal_parses: L,
) -> impl FillsServicePort<I>
where
    I: ryo_language::Instruments,
    R: RelationReadersServicePort<I>,
    F: FormatSyntaxServicePort + Send + Sync + 'static,
    P: RawFormatServicePort + Send + Sync + 'static,
    L: LiteralExpressionParsingServicePort + Send + Sync + 'static,
{
    super::service::FillsService::new(instruments, readers, formats, raw_fields, literal_parses)
}
