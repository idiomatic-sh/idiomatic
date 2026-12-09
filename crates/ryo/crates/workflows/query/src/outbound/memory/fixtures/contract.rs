//! Shared behavioral contract that every `MemoryPort` adapter and fake must pass.

use super::super::interface::MemoryPort;
use super::super::types::MemoryBytes;

/// Runs the shared `MemoryPort` contract against any healthy implementation.
pub(crate) fn check(adapter: &impl MemoryPort) {
    let budget = adapter
        .budget()
        .expect("healthy memory port resolves budget");
    assert!(
        u64::from(budget) > 0_u64,
        "resolved memory budget must be strictly positive"
    );
    let resident = adapter
        .resident_bytes()
        .expect("healthy memory port reads resident bytes");
    assert_eq!(
        resident,
        MemoryBytes::from(u64::from(resident)),
        "resident bytes must round-trip cleanly"
    );
}
