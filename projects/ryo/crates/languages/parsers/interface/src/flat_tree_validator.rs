//! Pure flat-tree and auxiliary-span invariant validation port.

/// Pure flat-tree and auxiliary-span invariant validation port contract.
pub mod interface;
#[cfg(any(test, feature = "testing"))]
/// Contract verifier and reference test validator for `FlatTreeValidatorServicePort`.
pub mod interface_test;
