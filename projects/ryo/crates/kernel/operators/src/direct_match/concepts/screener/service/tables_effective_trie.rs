//! Per-file collapsed effective root `TrieId` table skipping leading dead splits.

use super::super::constants::KF_ACTIVE;
use super::super::types::ScreenWorkerScratch;
use super::trie_eval;
use crate::direct_match::concepts::vm_ir::schema::{BitWord, TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_trie::schema::TrieNode;
use ryo_language::Flag;

/// Minimum retained capacity floor for per-program scratch tables on a worker.
const TABLE_RETAIN_FLOOR: usize = 512;

/// Collapse one syntax kind's root trie across all leading dead splits strictly from `trie_live`.
#[inline]
fn collapse_kind_root(trie_live: &[BitWord], arena: &[TrieNode], root_id: TrieId) -> TrieId {
    let mut cur = root_id;
    let limit = arena.len();
    for _ in 0..=limit {
        if trie_eval::trie_is_empty(cur) == Flag::Raised
            || trie_eval::trie_is_live(trie_live, cur) == Flag::Lowered
        {
            return TRIE_EMPTY;
        }
        let Ok(idx) = usize::try_from(cur.0) else {
            return cur;
        };
        let Some(node) = arena.get(idx) else {
            return cur;
        };
        match node {
            TrieNode::Split { key, wildcard }
                if trie_eval::split_branches_all_dead_live(trie_live, key) == Flag::Raised =>
            {
                cur = *wildcard;
            }
            TrieNode::Field {
                by_kind,
                any_kind,
                absent,
                multi_only,
                wildcard,
                ..
            } if trie_eval::kind_lut_all_dead_live(trie_live, by_kind) == Flag::Raised
                && trie_eval::trie_is_live(trie_live, *any_kind) == Flag::Lowered
                && trie_eval::trie_is_live(trie_live, *absent) == Flag::Lowered
                && trie_eval::trie_is_live(trie_live, *multi_only) == Flag::Lowered =>
            {
                cur = *wildcard;
            }
            TrieNode::Parent {
                by_kind, wildcard, ..
            }
            | TrieNode::ChildKind { by_kind, wildcard }
                if trie_eval::kind_lut_all_dead_live(trie_live, by_kind) == Flag::Raised =>
            {
                cur = *wildcard;
            }
            TrieNode::ChildFactScan(scan)
                if trie_eval::trie_is_live(trie_live, scan.next) == Flag::Lowered =>
            {
                cur = scan.wildcard;
            }
            TrieNode::ResetToRoot { next } => {
                cur = *next;
            }
            TrieNode::SingleLeaf { .. }
            | TrieNode::DirectLeaf(_)
            | TrieNode::ResumeLeaf(_)
            | TrieNode::Leaf(_)
            | TrieNode::Split { .. }
            | TrieNode::Field { .. }
            | TrieNode::ChildKind { .. }
            | TrieNode::ChildFactScan(_)
            | TrieNode::Parent { .. } => {
                return cur;
            }
        }
    }
    TRIE_EMPTY
}

impl ScreenWorkerScratch {
    /// Recompute `self.effective_kind_trie` once per cache miss from `trie_live` and `kind_tries`.
    pub(super) fn rebuild_effective_kind_trie(
        &mut self,
        arena: &[TrieNode],
        kind_tries: &[TrieId],
    ) {
        let kind_len = self.kind_flags.len();
        let cap = TABLE_RETAIN_FLOOR.max(kind_len);
        self.effective_kind_trie.clear();
        if self.effective_kind_trie.capacity() > cap.saturating_mul(2) {
            self.effective_kind_trie.shrink_to(cap);
        }
        self.effective_kind_trie.resize(kind_len, TRIE_EMPTY);
        for kidx in 0..kind_len {
            let Some(kf) = self.kind_flags.get_mut(kidx) else {
                continue;
            };
            if (kf.0 & KF_ACTIVE) == 0 {
                continue;
            }
            let root_id = match kind_tries.get(kidx) {
                Some(&id) => id,
                None => TRIE_EMPTY,
            };
            let eff = collapse_kind_root(&self.trie_live, arena, root_id);
            if trie_eval::trie_is_empty(eff) == Flag::Raised {
                kf.0 &= !KF_ACTIVE;
            }
            if let Some(slot) = self.effective_kind_trie.get_mut(kidx) {
                *slot = eff;
            }
        }
    }
}
