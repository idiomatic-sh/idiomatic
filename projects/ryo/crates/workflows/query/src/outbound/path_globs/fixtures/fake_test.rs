//! Runs the shared `PathGlobsOutboundPort` contract against [`PathGlobsFake`].

use super::super::contract::check;
use super::PathGlobsFake;

#[test]
fn passes_contract() {
    check(&PathGlobsFake);
}
