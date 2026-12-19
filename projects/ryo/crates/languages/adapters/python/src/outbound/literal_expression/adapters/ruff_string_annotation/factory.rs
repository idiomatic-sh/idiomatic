//! Construct the literal expression adapter for one worker.
use super::adapter::LiteralExpressionRuffStringAnnotationAdapter;
use crate::outbound::literal_expression::interface::LiteralExpressionOutboundPort;
use ryo_language::Instruments;

/// Bind the worker's instruments.
pub(crate) fn new<I>(instruments: I) -> impl LiteralExpressionOutboundPort
where
    I: Instruments,
{
    LiteralExpressionRuffStringAnnotationAdapter::new(instruments)
}
