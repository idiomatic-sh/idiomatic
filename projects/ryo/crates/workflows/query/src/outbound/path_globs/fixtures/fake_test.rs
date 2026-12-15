//! Runs the shared `PathGlobsOutboundPort` contract against [`PathGlobsFake`].
use super::PathGlobsFake;

#[test]
fn passes_contract() {
    crate::outbound::path_globs::fixtures::contract::check(&PathGlobsFake);
}
