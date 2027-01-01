//! Proof that `VmFake` satisfies the shared `VmOutboundPort` contract.

use super::VmFake;

#[test]
fn satisfies_vm_outbound_contract() {
    crate::outbound::vm::fixtures::contract::check(&VmFake);
}
