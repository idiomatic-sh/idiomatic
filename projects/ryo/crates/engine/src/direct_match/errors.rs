//! Compilation error contract for `direct_match`.

use thiserror::Error;

/// Compilation failure when lowering `&[MatchPlan]` into a `DirectProgram`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum DirectCompileError {
    /// A literal or condition regex failed to compile or violated structural regex rails.
    #[error("invalid regex in direct_match plan")]
    InvalidRegex,
    /// Two clauses in one pack specified conflicting comment directive grammars.
    #[error("conflicting comment directive grammar")]
    ConflictingCommentGrammar,
    /// Building the pack-wide Aho-Corasick literal screen failed.
    #[error("failed to build literal pre-screen automaton")]
    LiteralAutomaton,
    /// A keyed sibling edge (`EdgeKey::Equal`) failed compile-time provenance or acyclicity checks.
    #[error("cyclic or unbound EdgeKey::Equal")]
    CyclicEdgeKey,
    /// Invalid or aliased capture slot in a `StructuralMatch`.
    #[error("invalid or aliased capture slot in match plan")]
    InvalidCapture,
}
