//! Construct the literal expression adapter for one worker.

use crate::outbound::literal_expression::interface::LiteralExpressionOutboundPort;

/// Bind the worker's instruments.
pub(crate) fn new<I>(instruments: I) -> impl LiteralExpressionOutboundPort
where
    I: ryo_language::Instruments,
{
    super::adapter::LiteralExpressionRuffStringAnnotationAdapter::new(instruments)
}
