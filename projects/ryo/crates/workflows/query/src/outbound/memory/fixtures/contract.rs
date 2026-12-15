//! Shared behavioral contract that every `MemoryOutboundPort` adapter and fake must pass.

use super::super::interface::MemoryOutboundPort;

/// Runs the shared `MemoryOutboundPort` contract against any healthy implementation.
pub(crate) fn check(adapter: &impl MemoryOutboundPort) {
    let budget = adapter
        .budget()
        .expect("healthy memory port resolves budget");
    assert!(
        u64::from(budget) > 0_u64,
        "resolved memory budget must be strictly positive"
    );
    let second_budget = adapter
        .budget()
        .expect("second budget read succeeds cleanly");
    assert!(
        u64::from(second_budget) > 0_u64,
        "repeated budget read stays strictly positive"
    );
    let resident = adapter
        .resident_bytes()
        .expect("healthy memory port reads resident bytes");
    assert!(
        u64::from(resident) > 0_u64,
        "live resident byte reading must be strictly positive"
    );
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
