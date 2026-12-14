//! Bind the selected inputs to the `oxc_parser` syntax adapter.

use crate::domain::file_view::interface::ScriptParserServicePort;

/// Build the parser behind the syntax port.
#[must_use = "constructs the Oxc syntax adapter"]
pub(crate) fn new<I>(
    instruments: I,
    roles: impl crate::domain::numbered_fields::interface::NumberedFieldsServicePort<Instruments = I>,
    source: impl ryo_language::Trees + Send + Sync + 'static,
    flow_source: impl ryo_language::Trees + Send + Sync + 'static,
) -> impl ScriptParserServicePort<I>
where
    I: ryo_language::Instruments,
{
    super::adapter::SyntaxOxcParserAdapter::new(instruments, roles, source, flow_source)
}
