//! Passive data types and reusable per-worker screening scratch.

use crate::direct_match::schema::{BitWord, ClauseId, DescendBits, KindFlagBits, KindTokCount};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree::schema::TokenSelection;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Verdict {
    Pending,
    Matched,
    Missed,
}

/// Token-root scan plan computed per file after parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TokenRootPlan {
    /// Whether any active token-root clause may match tokens in this file.
    pub check_tokens: Flag,
    /// Lexical token selection required across active token-root clauses.
    pub selection: TokenSelection,
}

/// Phase-2 exclude walk activation status and token-root scan plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExcludePlan {
    /// No exclude clauses are admitted for any rule that produced an emit hit.
    Inactive,
    /// At least one exclude clause is active and requires a targeted Phase-2 walk.
    Active(TokenRootPlan),
}

/// Zero-copy borrowed view of active per-file screening tables.
#[derive(Clone, Copy, Debug)]
pub struct ActiveScreenView<'a> {
    /// Per-clause admission flags.
    pub admitted: &'a [Flag],
    /// Bitset mirror of admitted clauses.
    pub admitted_bits: &'a [BitWord],
    /// Admitted token-root clauses active for this file.
    pub active_token_roots: &'a [ClauseId],
    /// Per-kind bitmask (`KF_DESCEND | KF_ACTIVE | KF_CACHE_TOKS`).
    pub kind_flags: &'a [KindFlagBits],
    /// Per-`TrieNode` liveness flags for the current file.
    pub trie_live: &'a [Flag],
}

/// Reusable per-worker screening scratch buffers (zero per-file heap churn).
pub(super) struct ScreenWorkerScratch {
    pub(super) admitted: Vec<Flag>,
    pub(super) admitted_bits: Vec<BitWord>,
    pub(super) present_bits: Vec<BitWord>,
    pub(super) finder_cache: Vec<Verdict>,
    pub(super) regex_cache: Vec<Verdict>,
    pub(super) file_descend: DescendBits,
    pub(super) descend_unknown: Flag,
    pub(super) has_token_roots: Flag,
    pub(super) needs_tokens: Flag,
    pub(super) needs_cfg: Flag,
    pub(super) file_needs_ancestors: Flag,
    pub(super) active_token_roots: Vec<ClauseId>,
    pub(super) kind_flags: Vec<KindFlagBits>,
    pub(super) kind_tok_scratch: Vec<KindTokCount>,
    pub(super) trie_live: Vec<Flag>,
    pub(super) rule_has_emit: Vec<Flag>,
    pub(super) hit_rules: Vec<Flag>,
}
