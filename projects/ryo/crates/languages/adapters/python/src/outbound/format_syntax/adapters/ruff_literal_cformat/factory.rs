//! Construct the format syntax adapter for one worker.

use crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort;

/// Bind the worker's instruments.
pub(crate) fn new<I>(instruments: I) -> impl FormatSyntaxOutboundPort
where
    I: ryo_language::Instruments,
{
    super::adapter::FormatSyntaxRuffLiteralCformatAdapter::new(instruments)
}
