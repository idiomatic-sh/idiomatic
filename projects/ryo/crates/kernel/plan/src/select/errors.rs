//! Exhaustive typed lowering errors for fluent `Selector` arenas.

use thiserror::Error;

/// Failure when validating or lowering a fluent `Selector`, `Query`, `CountSelector`, or `CrossSelector`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum ArenaLowerError {
    /// Selector arena contained zero nodes or an out-of-bounds node index.
    #[error("selector arena is empty or contains an out-of-bounds node index")]
    InvalidArena,
    /// Selector arena edges formed a cycle or shared-parent graph exceeding tree structure.
    #[error("selector arena edges form a cycle or invalid non-tree graph")]
    CyclicArena,
    /// Selector attached predicates or directory companion checks incompatible with its evaluation stage.
    #[error("selector predicates or companion checks are incompatible with its stage")]
    InvalidStagePredicate,
    /// Line selector attached an edge axis other than `Prev`/`Next` or a non-line target.
    #[error("line selector edges only support `Prev` and `Next` line neighbors")]
    InvalidLineEdge,
    /// Join or group key list was empty.
    #[error("join or group key list cannot be empty")]
    EmptyJoinKeys,
    /// Ordered modifier (`gt`/`ge`/`lt`/`le`) was attached to a non-ordered text, affix, regex, or operator predicate.
    #[error(
        "ordered modifier (`gt`, `ge`, `lt`, `le`) is not supported on text, affix, regex, or operator predicates"
    )]
    OrderedTextModifierForbidden,
    /// Suppression policy was attached to a directory companion query over the built-in `files` relation.
    #[error("suppression policies are not supported on directory companion queries")]
    UnsupportedDirectorySuppression,
    /// Explicit `.lang(...)` scope was attached to a directory companion query over the built-in `files` relation.
    #[error("language scoping is not supported on directory companion queries")]
    UnsupportedDirectoryLanguage,
    /// Non-root emission target was attached to a directory companion query over the built-in `files` relation.
    #[error("explicit emission targets are not supported on directory companion queries")]
    UnsupportedDirectoryEmitTarget,
    /// An `.unless(...)` exclusion was attached to a directory companion query over the built-in `files` relation.
    #[error("exclusions are not supported on directory companion queries")]
    UnsupportedDirectoryExclusion,
    /// A nested branch target carried a `.lang(...)` scope that cannot apply below the query root.
    #[error("nested branch targets cannot declare a `.lang(...)` scope")]
    NestedBranchLanguageForbidden,
    /// A nested branch target carried file, glob, or directory constraints that cannot apply below the query root.
    #[error("nested branch targets cannot declare file, glob, or directory constraints")]
    NestedBranchFileFilterForbidden,
    /// A nested branch target carried a non-`Any` line containment scope (`line_inside` / `line_outside`).
    #[error("nested branch targets cannot declare `line_inside` or `line_outside` scopes")]
    NestedBranchLineScopeForbidden,
    /// A non-root selector node attempted to bind the reserved root handle `NodeVar::root()`.
    #[error("non-root selector node cannot bind reserved `NodeVar::root()` handle")]
    NonRootNodeRootBindingForbidden,
    /// Selector arena exceeded maximum node-visit or nesting-depth lowering budgets.
    #[error("selector arena exceeded maximum lowering depth or node budget")]
    BudgetExceeded,
}
