//! Builds the syntax adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes: settings, the connection or client the edge
//! opened, shared caches. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

use super::types::OpaqueMacros;

/// The `ra_ap_syntax` syntax adapter: rust-analyzer's parser, reading again the arguments of every macro call but those `opaque` names.
#[must_use = "a syntax adapter built by the factory must be wired into a use case"]
pub(crate) fn ra_ap_syntax<I, N, D, G>(
    opaque: OpaqueMacros<'static>,
    instruments: I,
    numbers: N,
    decoded: D,
    grammar: G,
) -> impl crate::outbound::syntax::interface::SyntaxOutboundPort
where
    I: ryo_language::Instruments,
    N: crate::domain::numeric_literals::interface::NumericLiterals + Send + Sync,
    D: ryo_language::Decoded + Send + Sync,
    G: crate::domain::syntax::interface::Syntax + Send + Sync,
{
    use super::adapters::ra_ap_syntax::{
        adapter::SyntaxRaApSyntaxAdapter,
        arguments::service::RustArgumentsService,
        writer::service::{RustStreamService, TokenWriterService},
    };
    let tokens = TokenWriterService::new(instruments.clone(), numbers, decoded, grammar);
    let arguments = RustArgumentsService::new(opaque, tokens, instruments.clone());
    let writer = RustStreamService::new(instruments.clone(), arguments);
    SyntaxRaApSyntaxAdapter::new(instruments, writer)
}
