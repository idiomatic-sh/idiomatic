//! Public contract probe limits and typed probe budget schemas.

/// Dedicated worker thread stack budget (128 KiB) proving O(1) call-stack parsing.
pub const STACK_PROBE_BYTES: usize = 128_usize * 1024_usize;

/// Shallow deep-nesting contract depth threshold (250 nested levels).
pub const SHALLOW_NESTING_DEPTH: usize = 250_usize;

/// Deep nesting contract depth threshold (1,000 nested levels).
pub const DEEP_NESTING_DEPTH: usize = 1_000_usize;

/// Typed nesting depth used to label bounded-stack deep-nesting probes.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProbeNestingDepth(usize);

impl From<usize> for ProbeNestingDepth {
    #[inline]
    fn from(depth: usize) -> Self {
        Self(depth)
    }
}

impl From<ProbeNestingDepth> for usize {
    #[inline]
    fn from(depth: ProbeNestingDepth) -> Self {
        depth.0
    }
}

/// Typed thread stack size budget in bytes for bounded-stack probe execution.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StackByteBudget(usize);

impl From<usize> for StackByteBudget {
    #[inline]
    fn from(bytes: usize) -> Self {
        Self(bytes)
    }
}

impl From<StackByteBudget> for usize {
    #[inline]
    fn from(budget: StackByteBudget) -> Self {
        budget.0
    }
}
