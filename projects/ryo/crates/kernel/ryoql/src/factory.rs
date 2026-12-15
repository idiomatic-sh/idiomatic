//! Compose batch parsing with the syntax reader and recorder selected by the caller.
use crate::parse::{self, interface::ParseServicePort};
use crate::ryo_ql_syntax::interface::Syntax;
use instrumentation::Instruments;

/// Read modules and rule batches with the same syntax reader.
#[must_use = "Use the parser to admit a catalog or a rule batch."]
pub fn new(syntax: impl Syntax, instruments: impl Instruments) -> impl ParseServicePort {
    parse::factory::new(syntax, instruments)
}
