//! Bind the parser to the selected syntax service and recorder.
use super::{interface::ParseServicePort, service::ParseService};
use crate::ryo_ql_syntax::interface::Syntax;
use instrumentation::Instruments;

/// Construct a parser for the lifetime of the worker.
pub(crate) fn new(syntax: impl Syntax, instruments: impl Instruments) -> impl ParseServicePort {
    ParseService::new(syntax, instruments)
}
