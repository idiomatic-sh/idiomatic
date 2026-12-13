//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// The `walk` use case over the language's real `cssparser` adapter.
#[must_use = "builds the concrete CSS walk for crate unit tests"]
pub(crate) fn walk()
-> crate::ProviderWalk<impl SyntaxOutboundPort<QuietKit>, QuietKit, crate::ProviderView<QuietKit>> {
    crate::build_walk(QuietKit)
}
