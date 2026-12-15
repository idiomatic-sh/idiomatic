//! Runs the shared `PathGlobsOutboundPort` contract against [`PathGlobsFake`].
use super::super::contract;
use super::PathGlobsFake;

#[test]
fn passes_contract() {
    contract::check(&PathGlobsFake);
}
