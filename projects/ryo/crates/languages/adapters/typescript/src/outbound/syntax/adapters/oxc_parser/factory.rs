//! Bind the selected inputs to the `oxc_parser` syntax adapter.

use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// Build the parser behind the syntax port.
#[must_use = "constructs the Oxc syntax adapter"]
pub(crate) fn new<I>(
    instruments: I,
    roles: impl crate::domain::numbered_fields::interface::NumberedFieldsServicePort<Instruments = I>,
    source: impl ryo_language::Trees + Send + Sync,
    flow_source: impl ryo_language::Trees + Send + Sync,
) -> impl SyntaxOutboundPort<I>
where
    I: ryo_language::Instruments,
{
    super::adapter::SyntaxOxcParserAdapter::new(instruments, roles, source, flow_source)
}
