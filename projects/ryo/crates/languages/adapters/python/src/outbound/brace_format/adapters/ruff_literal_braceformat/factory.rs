//! Construct the brace format adapter for one worker.

use crate::outbound::brace_format::interface::BraceFormatOutboundPort;

/// Bind the worker's instruments.
pub(crate) fn new<I>(instruments: I) -> impl BraceFormatOutboundPort
where
    I: ryo_language::Instruments,
{
    super::adapter::BraceFormatRuffLiteralBraceformatAdapter::new(instruments)
}
