//! Boxed payloads for regex and direct-child-fact `DecisionDag` dispatch nodes.

use crate::direct_match::concepts::vm_ir::schema::{
    CompiledFactTest, CompiledRegex, KindFilter, TrieId,
};
use ryo_language::{Flag, SyntaxProperty};

/// Boxed payload for `SplitKey::ScopedGuards` (1-cycle bitwise check against `input.active_guards`).
#[derive(Clone, Debug)]
pub(crate) struct ScopedGuardsSplit {
    /// Required active scoped-guard bits (`(active_guards & req) == req`).
    pub(crate) req: u64,
    /// Forbidden active scoped-guard bits (`(active_guards & forbid) == 0`).
    pub(crate) forbid: u64,
    /// Target child trie node when the active scoped guards satisfy `(req, forbid)`.
    pub(crate) next: TrieId,
}

/// Boxed payload for `SplitKey::FactRegex` (same-node borrowed-text fact regex/affix predicate).
#[derive(Clone, Debug)]
pub(crate) struct FactRegexSplit {
    /// Borrowed textual syntax property queried via `with_fact_bytes`.
    pub(crate) property: SyntaxProperty,
    /// Compiled regex or affix matcher evaluated against the borrowed fact bytes.
    pub(crate) regex: CompiledRegex,
    /// `Flag::Raised` for `Comparison::Matches`, `Flag::Lowered` for `Comparison::Excludes`.
    pub(crate) expect_match: Flag,
    /// Target child trie node when the fact is present and satisfies `expect_match`.
    pub(crate) next: TrieId,
}

/// Boxed payload for `SplitKey::TextRegex` (same-node source-text regex/affix predicate).
#[derive(Clone, Debug)]
pub(crate) struct TextRegexSplit {
    /// Compiled regex or affix matcher evaluated against the node's source bytes.
    pub(crate) regex: CompiledRegex,
    /// `Flag::Raised` for positive `matches`, `Flag::Lowered` for negative `excludes`.
    pub(crate) expect_match: Flag,
    /// Target child trie node when the source text satisfies `expect_match`.
    pub(crate) next: TrieId,
}

/// Optional borrowed-text fact predicate tested on each matching direct child in `TrieNode::ChildFactScan`.
#[derive(Clone, Debug)]
pub(crate) enum ChildScanFact {
    /// No fact predicate; only the child's syntax kind is checked.
    Any,
    /// Single borrowed-text fact predicate evaluated via `with_fact_bytes` + `check_fact_test_bytes`.
    Borrowed(Box<CompiledFactTest>),
}

/// Boxed payload for `TrieNode::ChildFactScan` (closed direct-child existence/absence scan).
#[derive(Clone, Debug)]
pub(crate) struct ChildFactScanData {
    /// Syntax kind filter applied to each direct child node.
    pub(crate) kinds: KindFilter,
    /// Optional single borrowed-text fact predicate tested on matching children.
    pub(crate) fact: ChildScanFact,
    /// `Flag::Raised` for `Seal::Exists`, `Flag::Lowered` for `Seal::Absent` / `Seal::Count(0)`.
    pub(crate) expect_exists: Flag,
    /// Target child trie node when the direct-child scan satisfies `expect_exists`.
    pub(crate) next: TrieId,
    /// Unconditional wildcard trie node.
    pub(crate) wildcard: TrieId,
}
