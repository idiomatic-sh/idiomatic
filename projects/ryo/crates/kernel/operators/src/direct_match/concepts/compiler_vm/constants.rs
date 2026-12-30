//! Initial capacities, bounds, and sentinels for flat VM bytecode emission.

use super::types::{DenseNodeIdx, VmReg};
use crate::direct_match::concepts::compiler_trie::types::TrailSlot;

/// Initial capacity of the VM instruction buffer.
pub(crate) const VM_INIT_CAP: usize = 16;

/// Sentinel register index indicating no pre-seeded VM register is assigned.
pub(crate) const NO_VM_REG: VmReg = VmReg(u8::MAX);

/// Sentinel trail slot indicating an unresolved `DagTrail` binding.
pub(crate) const NO_TRAIL_SLOT: TrailSlot = TrailSlot(u8::MAX);

/// Sentinel dense node index indicating table overflow or unresolved node.
pub(crate) const NO_DENSE_NODE: DenseNodeIdx = DenseNodeIdx(u8::MAX);

/// Upper bound on parent-pointer hops when walking `field_bindings`.
pub(crate) const MAX_TRAIL_HOPS: usize = 128;

/// Retained stack capacity cap for reusable `MatchValue` traversal stacks.
pub(crate) const VALUE_STACK_RETAIN_CAP: usize = 64;
