//! Compilation error contract for `direct_match`.

use ryo_language::SyntaxProperty;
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
    /// Wildcard root (`match _`) is forbidden; every node/element root must name explicit kind(s).
    #[error("wildcard root is forbidden; name explicit root kind(s)")]
    WildcardRoot,
    /// Two or more sibling unkeyed unbounded axes on one node form an O(N^2) Cartesian product.
    #[error(
        "unkeyed sibling unbounded scans are forbidden; use `declaration`/`shadowed`, keyed edges, or bounded quantifiers"
    )]
    CartesianDescendantScan,
    /// A clause demands a `SyntaxProperty` not supported by the target language provider.
    #[error("syntax property `{0:?}` is not supported by this provider")]
    UnsupportedProperty(SyntaxProperty),
    /// A single clause lowered into more VM operations than the 16-bit PC limit (`65,535`).
    #[error("compiled VM bytecode program exceeds maximum operation capacity")]
    VmCapacityExceeded,
    /// An unkinded flat clause (`line` or wildcard `token _`) lacks any indexable discriminator.
    #[error(
        "unkinded flat clause lacks any indexable lexical, length, or positional discriminator"
    )]
    UnindexableClause,
}
