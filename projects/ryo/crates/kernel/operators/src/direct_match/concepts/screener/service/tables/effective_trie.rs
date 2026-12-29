//! Per-file collapsed effective root `TrieId` table skipping leading dead splits.

use super::TABLE_RETAIN_FLOOR;
use crate::direct_match::concepts::screener::constants::KF_ACTIVE;
use crate::direct_match::concepts::screener::types::ScreenWorkerScratch;
use crate::direct_match::concepts::vm_ir::schema::{TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_ir::trie::TrieNode;
use crate::direct_match::concepts::vm_ir::trie::eval::{
    kind_lut_all_dead_live, split_branches_all_dead_live, trie_is_empty, trie_is_live,
};
use crate::direct_match::schema::BitWord;
use ryo_language::Flag;

/// Collapse one syntax kind's root trie across all leading dead splits strictly from `trie_live`.
#[inline]
fn collapse_kind_root(trie_live: &[BitWord], arena: &[TrieNode], root_id: TrieId) -> TrieId {
    let mut cur = root_id;
    let limit = arena.len();
    for _ in 0..=limit {
        if trie_is_empty(cur) == Flag::Raised || trie_is_live(trie_live, cur) == Flag::Lowered {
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
                if split_branches_all_dead_live(trie_live, key) == Flag::Raised =>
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
            } if kind_lut_all_dead_live(trie_live, by_kind) == Flag::Raised
                && trie_is_live(trie_live, *any_kind) == Flag::Lowered
                && trie_is_live(trie_live, *absent) == Flag::Lowered
                && trie_is_live(trie_live, *multi_only) == Flag::Lowered =>
            {
                cur = *wildcard;
            }
            TrieNode::Parent {
                by_kind, wildcard, ..
            }
            | TrieNode::ChildKind { by_kind, wildcard }
                if kind_lut_all_dead_live(trie_live, by_kind) == Flag::Raised =>
            {
                cur = *wildcard;
            }
            TrieNode::ChildFactScan(scan)
                if trie_is_live(trie_live, scan.next) == Flag::Lowered =>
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

/// Recompute `scratch.effective_kind_trie` once per cache miss from `trie_live` and `kind_tries`.
pub(super) fn rebuild_effective_kind_trie(
    scratch: &mut ScreenWorkerScratch,
    arena: &[TrieNode],
    kind_tries: &[TrieId],
) {
    let kind_len = scratch.kind_flags.len();
    let cap = TABLE_RETAIN_FLOOR.max(kind_len);
    scratch.effective_kind_trie.clear();
    if scratch.effective_kind_trie.capacity() > cap.saturating_mul(2) {
        scratch.effective_kind_trie.shrink_to(cap);
    }
    scratch.effective_kind_trie.resize(kind_len, TRIE_EMPTY);
    for kidx in 0..kind_len {
        let Some(kf) = scratch.kind_flags.get_mut(kidx) else {
            continue;
        };
        if (kf.0 & KF_ACTIVE) == 0 {
            continue;
        }
        let root_id = kind_tries.get(kidx).copied().unwrap_or(TRIE_EMPTY);
        let eff = collapse_kind_root(&scratch.trie_live, arena, root_id);
        if trie_is_empty(eff) == Flag::Raised {
            kf.0 &= !KF_ACTIVE;
        }
        if let Some(slot) = scratch.effective_kind_trie.get_mut(kidx) {
            *slot = eff;
        }
    }
}
