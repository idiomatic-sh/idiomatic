//! Static recursion depth and node budgets enforced on host parameter trees.

/// Maximum nesting depth permitted in a recursive `ParamValue` tree.
pub const MAX_PARAM_DEPTH: usize = 32_usize;
/// Maximum total parameter value nodes permitted per `RuleEntry`.
pub const MAX_PARAM_NODES: usize = 4_096_usize;

/// Bounded depth and node limits enforced when validating a recursive host parameter tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ParamLimits {
    /// Maximum nesting depth permitted from a parameter root.
    pub max_depth: usize,
    /// Maximum total parameter nodes permitted across one rule entry.
    pub max_nodes: usize,
}
