//! Bind the selected inputs to the `ra_ap_syntax` syntax adapter.

use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::OpaqueMacros;

/// Build the parser behind the syntax port.
#[must_use = "a syntax adapter built by the factory must be wired into a use case"]
pub(crate) fn new(
    opaque: OpaqueMacros<'static>,
    instruments: impl ryo_language::Instruments,
) -> impl SyntaxOutboundPort {
    super::adapter::SyntaxRaApSyntaxAdapter::new(opaque, instruments)
}
