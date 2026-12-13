//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// The `walk` use case over the language's real syntax adapter.
#[must_use = "returns the HTML walk use case wired with the real SWC adapter"]
pub(crate) fn walk() -> crate::ProviderWalk<
    impl SyntaxOutboundPort,
    QuietKit,
    crate::ProviderView<QuietKit, crate::SyntaxService<QuietKit>>,
> {
    crate::build_walk(QuietKit)
}

/// The `project` use case for HTML.
#[must_use = "returns the HTML project contract instance"]
pub(crate) fn project() -> crate::ProviderProject<QuietKit> {
    crate::build_project(QuietKit)
}

/// Real parser with both document and token readers bound to the quiet fixture kit.
pub(crate) fn syntax() -> impl SyntaxOutboundPort {
    crate::build_syntax(
        QuietKit,
        crate::domain::syntax::service::SyntaxService::new(QuietKit),
    )
}
