//! Compile-time structural bounds for syntax prefix tree patterns.

/// Maximum number of tree-position registers supported in one compiled tree pattern.
pub(crate) const MAX_PATTERN_REGS: usize = 8;

/// Maximum number of branches fused into one [`super::types::MatcherPlan::Union`] node.
pub(crate) const MAX_UNION_BRANCHES: usize = 16;

/// Stable recorder key for compiling a syntax prefix program.
pub(crate) const COMPILE_PROGRAM: &str =
    "ryo_operators::prepare::concepts::prefix::service::compile_program";
