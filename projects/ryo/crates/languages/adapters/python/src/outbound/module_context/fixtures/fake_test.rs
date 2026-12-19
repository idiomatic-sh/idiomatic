//! The `module_context` port's fake runs the port's contract.
use super::ModuleContextFake;

#[test]
fn succeeds() {
    crate::outbound::module_context::fixtures::contract::check(&ModuleContextFake);
}
