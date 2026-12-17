//! Bind the parser to the selected syntax service and recorder.
use super::interface::ParseServicePort;
use super::service::ParseService;
use crate::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
use instrumentation::Instruments;

/// Construct a parser for the lifetime of the worker.
pub(crate) fn new(
    syntax: impl RyoQlSyntaxServicePort,
    instruments: impl Instruments,
) -> impl ParseServicePort {
    ParseService::new(syntax, instruments)
}
