//! Per-file collapsed effective root `TrieId` table skipping leading dead splits.

use super::super::constants::KF_ACTIVE;
use super::super::types::{RootCollapseStep, ScreenWorkerScratch};
use crate::direct_match::concepts::vm_ir::schema::{TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_trie::schema::{SplitKey, TrieNode};
use ryo_language::Flag;

/// Minimum retained capacity floor for per-program scratch tables on a worker.
const TABLE_RETAIN_FLOOR: usize = 512;

impl ScreenWorkerScratch {
    /// Return whether `node` has all constrained branches dead and can advance to its wildcard target.
    #[inline]
    fn step_dead_root(&self, node: &TrieNode) -> RootCollapseStep {
        match node {
            TrieNode::Split { key, wildcard } => {
                let all_dead = match key {
                    SplitKey::FactZero { next, .. }
                    | SplitKey::FactCmpSpan { next, .. }
                    | SplitKey::HasSemanticEdge { next, .. }
                    | SplitKey::HasByte { next, .. }
                    | SplitKey::NotInText { next, .. }
                    | SplitKey::NotInStaticName { next, .. }
                    | SplitKey::NotInStringDecoded { next, .. } => {
                        self.trie_is_live(*next) == Flag::Lowered
                    }
                    SplitKey::FactRegex(split) => self.trie_is_live(split.next) == Flag::Lowered,
                    SplitKey::TextRegex(split) => self.trie_is_live(split.next) == Flag::Lowered,
                    SplitKey::ScopedGuards(split) => self.trie_is_live(split.next) == Flag::Lowered,
                    SplitKey::BindingState(table) => {
                        self.trie_slice_all_dead(table.as_slice()) == Flag::Raised
                    }
                    SplitKey::BindingAccess(table) => {
                        self.trie_slice_all_dead(table.as_slice()) == Flag::Raised
                    }
                    SplitKey::Text(trie)
                    | SplitKey::StaticName(trie)
                    | SplitKey::QualifiedName(trie)
                    | SplitKey::BindingKind(trie)
                    | SplitKey::BindingTargetText(trie)
                    | SplitKey::BindingTarget(trie)
                    | SplitKey::Op(trie) => self.text_trie_all_dead(trie) == Flag::Raised,
                    SplitKey::Tag(lut) | SplitKey::ParentKind(lut) => {
                        self.kind_lut_all_dead(lut) == Flag::Raised
                    }
                    SplitKey::FirstByte(fb) => {
                        self.clause_set_is_live(&fb.branch_clauses) == Flag::Lowered
                    }
                };
                if all_dead {
                    RootCollapseStep::Advance(*wildcard)
                } else {
                    RootCollapseStep::Stop
                }
            }
            TrieNode::Field {
                by_kind,
                any_kind,
                absent,
                multi_only,
                wildcard,
                ..
            } if self.kind_lut_all_dead(by_kind) == Flag::Raised
                && self.trie_is_live(*any_kind) == Flag::Lowered
                && self.trie_is_live(*absent) == Flag::Lowered
                && self.trie_is_live(*multi_only) == Flag::Lowered =>
            {
                RootCollapseStep::Advance(*wildcard)
            }
            TrieNode::Parent {
                by_kind, wildcard, ..
            }
            | TrieNode::ChildKind { by_kind, wildcard }
                if self.kind_lut_all_dead(by_kind) == Flag::Raised =>
            {
                RootCollapseStep::Advance(*wildcard)
            }
            TrieNode::ChildFactScan(scan) if self.trie_is_live(scan.next) == Flag::Lowered => {
                RootCollapseStep::Advance(scan.wildcard)
            }
            TrieNode::ResetToRoot { next } => RootCollapseStep::Advance(*next),
            TrieNode::SingleLeaf { .. }
            | TrieNode::DirectLeaf(_)
            | TrieNode::ResumeLeaf(_)
            | TrieNode::Leaf(_)
            | TrieNode::Field { .. }
            | TrieNode::ChildKind { .. }
            | TrieNode::ChildFactScan(_)
            | TrieNode::Parent { .. } => RootCollapseStep::Stop,
        }
    }

    /// Collapse one syntax kind's root trie across leading dead splits strictly from `admitted_bits` + `trie_live`.
    #[inline]
    fn collapse_kind_root(&self, arena: &[TrieNode], root_id: TrieId) -> TrieId {
        let mut cur = root_id;
        let limit = arena.len();
        for _ in 0..=limit {
            if self.trie_is_live(cur) == Flag::Lowered {
                return TRIE_EMPTY;
            }
            let Ok(idx) = usize::try_from(cur.0) else {
                return cur;
            };
            let Some(node) = arena.get(idx) else {
                return cur;
            };
            match self.step_dead_root(node) {
                RootCollapseStep::Advance(next) => cur = next,
                RootCollapseStep::Stop => return cur,
            }
        }
        TRIE_EMPTY
    }

    /// Recompute `self.effective_kind_trie` once per cache miss from `admitted_bits`, `trie_live`, and `kind_tries`.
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
            let active = self
                .kind_flags
                .get(kidx)
                .is_some_and(|kf| (kf.0 & KF_ACTIVE) != 0);
            if !active {
                continue;
            }
            let root_id = match kind_tries.get(kidx) {
                Some(&id) => id,
                None => TRIE_EMPTY,
            };
            let eff = self.collapse_kind_root(arena, root_id);
            if eff.0 == TRIE_EMPTY.0
                && let Some(kf) = self.kind_flags.get_mut(kidx)
            {
                kf.0 &= !KF_ACTIVE;
            }
            if let Some(slot) = self.effective_kind_trie.get_mut(kidx) {
                *slot = eff;
            }
        }
    }
}
