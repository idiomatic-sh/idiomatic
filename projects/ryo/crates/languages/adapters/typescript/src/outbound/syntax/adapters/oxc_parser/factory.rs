//! Bind the selected inputs to the `oxc_parser` syntax adapter.
use super::adapter::SyntaxOxcParserAdapter;
use crate::domain::file_view::interface::ScriptParserServicePort;
use crate::domain::numbered_fields::interface::NumberedFieldsServicePort;
use ryo_language::{Instruments, Trees};

/// Build the parser behind the syntax port.
#[must_use = "constructs the Oxc syntax adapter"]
pub(crate) fn new<I>(
    instruments: I,
    roles: impl NumberedFieldsServicePort<Instruments = I>,
    source: impl Trees + Send + Sync + 'static,
    flow_source: impl Trees + Send + Sync + 'static,
) -> impl ScriptParserServicePort<I>
where
    I: Instruments,
{
    SyntaxOxcParserAdapter::new(instruments, roles, source, flow_source)
}
