//! Explicit-stack cursor traversal for multi-branch and non-root `DispatchTrie` steps.

use super::TrieDispatchState;
use super::gates::{SiblingEdgesCache, SingleLeafSpec, gate_is_trivial, resolve_sib_edges};
use super::lookup::{kind_lut_get, live_or_empty, lookup_split, trie_is_empty, trie_is_live};
use super::stack::{PoppedFrame, TrieFrame, TrieFrameStack};
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::trie_dispatch::interface::TrieDispatchInput;
use crate::direct_match::concepts::vm_ir::schema::{TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_ir::trie::{ClauseSet, KindLut, SplitKey, TrieNode};
use crate::direct_match::schema::{BitWord, ClauseId, DedupGen};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{FieldChild, KindMask, NodeFacts};
use ryo_language::{FieldCode, Flag};

/// Maximum retained capacity of `DispatchCursor::field_buf` across AST nodes.
const FIELD_BUF_RETAIN_CAP: usize = 64;

/// Zero-overhead iterator over set bit positions (`0..64`) of a single `u64` word.
struct SetBits(u64);

impl Iterator for SetBits {
    type Item = usize;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.0 == 0 {
            return None;
        }
        let bit = usize::try_from(self.0.trailing_zeros()).ok()?;
        self.0 &= self.0 - 1;
        Some(bit)
    }
}

/// Return `Flag::Raised` if every constrained branch of `key` is dead in `trie_live`,
/// allowing the cursor to skip `tree.fact()` / `has_semantic_edge()` / byte scanning completely.
#[inline]
fn split_branches_all_dead(trie_live: &[BitWord], key: &SplitKey) -> Flag {
    let dead = match key {
        SplitKey::FactZero { next, .. }
        | SplitKey::FactCmpSpan { next, .. }
        | SplitKey::HasSemanticEdge { next, .. }
        | SplitKey::HasByte { next, .. } => trie_is_live(trie_live, *next) == Flag::Lowered,
        SplitKey::BindingState(table) => {
            let [b0, b1, b2, b3] = **table;
            trie_is_live(trie_live, b0) == Flag::Lowered
                && trie_is_live(trie_live, b1) == Flag::Lowered
                && trie_is_live(trie_live, b2) == Flag::Lowered
                && trie_is_live(trie_live, b3) == Flag::Lowered
        }
        SplitKey::BindingAccess(table) => {
            let [b0, b1, b2, b3, b4] = **table;
            trie_is_live(trie_live, b0) == Flag::Lowered
                && trie_is_live(trie_live, b1) == Flag::Lowered
                && trie_is_live(trie_live, b2) == Flag::Lowered
                && trie_is_live(trie_live, b3) == Flag::Lowered
                && trie_is_live(trie_live, b4) == Flag::Lowered
        }
        SplitKey::Tag(_)
        | SplitKey::Text(_)
        | SplitKey::StaticName(_)
        | SplitKey::QualifiedName(_)
        | SplitKey::BindingKind(_)
        | SplitKey::BindingTarget(_)
        | SplitKey::Op(_)
        | SplitKey::ParentKind(_)
        | SplitKey::FirstByte(_) => false,
    };
    if dead { Flag::Raised } else { Flag::Lowered }
}

/// Report whether `id` points to a terminal leaf node (`SingleLeaf` or `Leaf`) that ignores `cursor.cur`.
#[inline]
fn is_terminal_leaf(arena: &[TrieNode], id: TrieId) -> Flag {
    let leaf = usize::try_from(id.0)
        .ok()
        .and_then(|idx| arena.get(idx))
        .is_some_and(|node| matches!(node, TrieNode::SingleLeaf { .. } | TrieNode::Leaf(_)));
    if leaf { Flag::Raised } else { Flag::Lowered }
}

/// Fields unpacked from `TrieNode::Field`.
pub(super) struct FieldBranch<'a> {
    /// Syntax field queried on `cursor.cur`.
    field: FieldCode,
    /// Kind lookup table for matching field children.
    by_kind: &'a KindLut,
    /// Wildcard trie for any field child kind.
    any_kind: TrieId,
    /// Trie branch taken when the field has zero children.
    absent: TrieId,
    /// Trie branch taken when the field has multiple children.
    multi_only: TrieId,
    /// Unconditional wildcard branch.
    wildcard: TrieId,
}

/// Mutable traversal cursor threaded through per-node trie dispatch steps.
pub(super) struct DispatchCursor<'a, Node> {
    /// Current syntax node under inspection.
    pub(super) cur: Node,
    /// Cached node facts for `cur`.
    pub(super) cur_facts: NodeFacts,
    /// Current trie node identifier.
    pub(super) cur_id: TrieId,
    /// Current deduplication generation.
    pub(super) dedup_gen: DedupGen,
    /// Lazily resolved sibling-edge cache for the root node.
    pub(super) sib_edges: SiblingEdgesCache,
    /// Reusable deduplication state from `TrieDispatchService`.
    pub(super) state: &'a mut TrieDispatchState,
    /// Reusable child buffer.
    pub(super) field_buf: &'a mut Vec<Node>,
    /// Explicit inline-first branch stack.
    pub(super) stack: &'a mut TrieFrameStack<Node>,
    /// Output clause buffer populated for the current visited root node.
    pub(super) out: &'a mut Vec<ClauseId>,
}

impl<Node: Copy> DispatchCursor<'_, Node> {
    /// Allocate or reuse a non-zero deduplication generation for branching trie traversal.
    #[inline]
    fn advance_gen(&mut self, dedup_gen: DedupGen) -> DedupGen {
        if dedup_gen.0 != 0 {
            return dedup_gen;
        }
        let next = self.state.node_gen.0.wrapping_add(1);
        self.state.node_gen = if next == 0 {
            DedupGen(1)
        } else {
            DedupGen(next)
        };
        self.state.node_gen
    }

    /// Push a branch onto `self.stack` when `id` is non-empty and live in `trie_live`.
    #[inline]
    fn push_if_live(&mut self, trie_live: &[BitWord], id: TrieId) {
        if trie_is_empty(id) == Flag::Lowered && trie_is_live(trie_live, id) == Flag::Raised {
            self.stack.push(TrieFrame {
                cur: self.cur,
                cur_facts: self.cur_facts,
                id,
                dedup_gen: self.dedup_gen,
            });
        }
    }

    /// Emit all admitted clauses from one bitset word of a trie leaf.
    #[inline]
    fn emit_leaf_word<T>(
        &mut self,
        tree: &T,
        active: ActiveScreenView<'_>,
        input: &TrieDispatchInput<'_, Node>,
        word_idx: u16,
        mask: u64,
    ) where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        let Some(&admitted) = active.admitted_bits.get(usize::from(word_idx)) else {
            return;
        };
        let live = mask & admitted.0;
        for bit in SetBits(live) {
            let clause_id = ClauseId((usize::from(word_idx) << 6_u32) | bit);
            let Some(&gate) = input.program.body.fast_gates.get(clause_id.0) else {
                continue;
            };
            if self.dedup_gen.0 == 0 && gate_is_trivial(gate) == Flag::Raised {
                self.out.push(clause_id);
            } else {
                let edges = resolve_sib_edges(tree, input.root, &mut self.sib_edges, gate);
                if self
                    .state
                    .admit_leaf_gate(edges, input, clause_id, gate, self.dedup_gen)
                    == Flag::Raised
                {
                    self.out.push(clause_id);
                }
            }
        }
    }

    /// Evaluate a `TrieNode::SingleLeaf` node and emit its clause if admitted.
    #[inline]
    fn step_single_leaf<T>(
        &mut self,
        tree: &T,
        active: ActiveScreenView<'_>,
        input: &TrieDispatchInput<'_, Node>,
        spec: &SingleLeafSpec,
    ) where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        if active
            .admitted_bits
            .get(usize::from(spec.word))
            .is_some_and(|admitted| (admitted.0 & spec.bit) != 0)
        {
            let clause_id = ClauseId(usize::from(spec.cid));
            if self.dedup_gen.0 == 0 && gate_is_trivial(spec.gate) == Flag::Raised {
                self.out.push(clause_id);
            } else {
                let edges = resolve_sib_edges(tree, input.root, &mut self.sib_edges, spec.gate);
                if self
                    .state
                    .admit_leaf_gate(edges, input, clause_id, spec.gate, self.dedup_gen)
                    == Flag::Raised
                {
                    self.out.push(clause_id);
                }
            }
        }
        self.cur_id = TRIE_EMPTY;
    }

    /// Evaluate a multi-clause `TrieNode::Leaf` node.
    #[inline]
    fn step_leaf<T>(
        &mut self,
        tree: &T,
        active: ActiveScreenView<'_>,
        input: &TrieDispatchInput<'_, Node>,
        leaf: &ClauseSet,
    ) where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        self.emit_leaf_word(tree, active, input, leaf.word0, leaf.mask0);
        for &(word_idx, mask) in &leaf.extra {
            self.emit_leaf_word(tree, active, input, word_idx, mask);
        }
        self.cur_id = TRIE_EMPTY;
    }

    /// Advance cursor for an absent field, avoiding stack push/pop when `absent` is dead.
    #[inline]
    fn step_absent_field(&mut self, trie_live: &[BitWord], absent: TrieId, wildcard: TrieId) {
        let absent_live = live_or_empty(trie_live, absent);
        if trie_is_empty(absent_live) == Flag::Lowered {
            self.push_if_live(trie_live, wildcard);
            self.cur_id = absent_live;
        } else {
            self.cur_id = live_or_empty(trie_live, wildcard);
        }
    }

    /// Descend into a single resolved field child node, queuing `wildcard` and `any_kind` only when needed.
    #[inline]
    fn step_single_field_child<T>(
        &mut self,
        tree: &T,
        arena: &[TrieNode],
        trie_live: &[BitWord],
        child: Node,
        branch: &FieldBranch<'_>,
    ) where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        let child_kind = tree.node_kind(child);
        let sub_live = live_or_empty(trie_live, kind_lut_get(branch.by_kind, child_kind));
        let any_live = live_or_empty(trie_live, branch.any_kind);
        let has_sub = trie_is_empty(sub_live) == Flag::Lowered;
        let has_any = trie_is_empty(any_live) == Flag::Lowered;
        if has_sub || has_any {
            self.push_if_live(trie_live, branch.wildcard);
            let sub_needs_child = has_sub && is_terminal_leaf(arena, sub_live) == Flag::Lowered;
            let any_needs_child = has_any && is_terminal_leaf(arena, any_live) == Flag::Lowered;
            if sub_needs_child || any_needs_child {
                let child_facts = tree.node(child);
                self.cur = child;
                self.cur_facts = child_facts;
            }
            if has_sub {
                if has_any {
                    self.stack.push(TrieFrame {
                        cur: self.cur,
                        cur_facts: self.cur_facts,
                        id: any_live,
                        dedup_gen: self.dedup_gen,
                    });
                }
                self.cur_id = sub_live;
            } else {
                self.cur_id = any_live;
            }
        } else {
            self.cur_id = live_or_empty(trie_live, branch.wildcard);
        }
    }

    /// Push live child branches for a multi-valued field, deduplicating pure terminal leaf branches.
    #[inline]
    fn step_multi_field_children<T>(
        &mut self,
        tree: &T,
        arena: &[TrieNode],
        trie_live: &[BitWord],
        branch: &FieldBranch<'_>,
        base: usize,
        end: usize,
    ) where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        self.push_if_live(trie_live, branch.wildcard);
        self.push_if_live(trie_live, branch.multi_only);
        let any_live = live_or_empty(trie_live, branch.any_kind);
        let has_any = trie_is_empty(any_live) == Flag::Lowered;
        let any_is_leaf = if has_any {
            is_terminal_leaf(arena, any_live)
        } else {
            Flag::Lowered
        };
        let any_per_child = if has_any && any_is_leaf == Flag::Lowered {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let has_by_kind = if matches!(branch.by_kind, KindLut::Empty) {
            Flag::Lowered
        } else {
            Flag::Raised
        };
        if has_any || has_by_kind == Flag::Raised {
            let cur_gen = self.advance_gen(self.dedup_gen);
            if has_any && any_is_leaf == Flag::Raised {
                self.stack.push(TrieFrame {
                    cur: self.cur,
                    cur_facts: self.cur_facts,
                    id: any_live,
                    dedup_gen: cur_gen,
                });
            }
            if (has_by_kind == Flag::Raised || any_per_child == Flag::Raised)
                && let Some(children) = self.field_buf.get(base..end)
            {
                let mut seen_leaf_kinds = KindMask::EMPTY;
                for &child in children.iter().rev() {
                    let (sub_live, sub_is_leaf) = if has_by_kind == Flag::Raised {
                        let child_kind = tree.node_kind(child);
                        if seen_leaf_kinds[child_kind] == Flag::Raised {
                            (TRIE_EMPTY, Flag::Lowered)
                        } else {
                            let cand =
                                live_or_empty(trie_live, kind_lut_get(branch.by_kind, child_kind));
                            if trie_is_empty(cand) == Flag::Raised {
                                seen_leaf_kinds.extend([child_kind]);
                                (TRIE_EMPTY, Flag::Lowered)
                            } else if is_terminal_leaf(arena, cand) == Flag::Raised {
                                seen_leaf_kinds.extend([child_kind]);
                                (cand, Flag::Raised)
                            } else {
                                (cand, Flag::Lowered)
                            }
                        }
                    } else {
                        (TRIE_EMPTY, Flag::Lowered)
                    };
                    let has_sub = trie_is_empty(sub_live) == Flag::Lowered;
                    if !has_sub && any_per_child == Flag::Lowered {
                        continue;
                    }
                    let (frame_cur, frame_facts) = if any_per_child == Flag::Raised
                        || (has_sub && sub_is_leaf == Flag::Lowered)
                    {
                        (child, tree.node(child))
                    } else {
                        (self.cur, self.cur_facts)
                    };
                    if any_per_child == Flag::Raised {
                        self.stack.push(TrieFrame {
                            cur: frame_cur,
                            cur_facts: frame_facts,
                            id: any_live,
                            dedup_gen: cur_gen,
                        });
                    }
                    if has_sub {
                        self.stack.push(TrieFrame {
                            cur: frame_cur,
                            cur_facts: frame_facts,
                            id: sub_live,
                            dedup_gen: cur_gen,
                        });
                    }
                }
            }
        }
        self.field_buf.truncate(base);
        let retain_cap = FIELD_BUF_RETAIN_CAP.max(base);
        if self.field_buf.capacity() > retain_cap {
            self.field_buf.shrink_to(retain_cap);
        }
        self.cur_id = TRIE_EMPTY;
    }

    /// Evaluate a `TrieNode::Field` dispatch node across absent, single, and multi-valued fields.
    #[inline]
    pub(super) fn step_field_node<T>(
        &mut self,
        tree: &T,
        arena: &[TrieNode],
        trie_live: &[BitWord],
        branch: &FieldBranch<'_>,
    ) where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        match tree.field_child(self.cur, branch.field) {
            FieldChild::Absent => self.step_absent_field(trie_live, branch.absent, branch.wildcard),
            FieldChild::Single(child) => {
                self.step_single_field_child(tree, arena, trie_live, child, branch);
            }
            FieldChild::Multiple => {
                let base = self.field_buf.len();
                tree.field_children(self.cur, branch.field, self.field_buf);
                let end = self.field_buf.len();
                let count = end - base;
                if count == 0 {
                    self.field_buf.truncate(base);
                    let retain_cap = FIELD_BUF_RETAIN_CAP.max(base);
                    if self.field_buf.capacity() > retain_cap {
                        self.field_buf.shrink_to(retain_cap);
                    }
                    self.step_absent_field(trie_live, branch.absent, branch.wildcard);
                } else if count == 1 {
                    let single = self.field_buf.get(base).copied();
                    self.field_buf.truncate(base);
                    let retain_cap = FIELD_BUF_RETAIN_CAP.max(base);
                    if self.field_buf.capacity() > retain_cap {
                        self.field_buf.shrink_to(retain_cap);
                    }
                    if let Some(child) = single {
                        self.step_single_field_child(tree, arena, trie_live, child, branch);
                    } else {
                        self.cur_id = live_or_empty(trie_live, branch.wildcard);
                    }
                } else {
                    self.step_multi_field_children(tree, arena, trie_live, branch, base, end);
                }
            }
        }
    }

    /// Evaluate a `TrieNode::Split` dispatch node, skipping dead constrained branches without tree queries.
    #[inline]
    fn step_split_node<T>(
        &mut self,
        tree: &T,
        trie_live: &[BitWord],
        input: &TrieDispatchInput<'_, Node>,
        key: &SplitKey,
        wildcard: TrieId,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        if split_branches_all_dead(trie_live, key) == Flag::Raised {
            self.cur_id = live_or_empty(trie_live, wildcard);
            return Ok(());
        }
        let sub = match lookup_split(tree, input, key, self.cur, self.cur_facts) {
            Ok(id) => id,
            Err(err) => {
                self.stack.reset();
                return Err(err);
            }
        };
        if trie_is_empty(sub) == Flag::Lowered && trie_is_live(trie_live, sub) == Flag::Raised {
            if trie_is_empty(wildcard) == Flag::Lowered {
                self.push_if_live(trie_live, wildcard);
            }
            self.cur_id = sub;
        } else {
            self.cur_id = live_or_empty(trie_live, wildcard);
        }
        Ok(())
    }

    /// Evaluate a `TrieNode::Parent` dispatch node.
    #[inline]
    fn step_parent_node<T>(
        &mut self,
        tree: &T,
        trie_live: &[BitWord],
        input: &TrieDispatchInput<'_, Node>,
        steps: u8,
        by_kind: &KindLut,
        wildcard: TrieId,
    ) where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        let step_n = usize::from(steps);
        if let Some(anc_idx) = input.ancestors.len().checked_sub(step_n)
            && let Some(&par) = input.ancestors.get(anc_idx)
        {
            let sub_live = live_or_empty(trie_live, kind_lut_get(by_kind, par.kind));
            if trie_is_empty(sub_live) == Flag::Lowered {
                self.push_if_live(trie_live, wildcard);
                if is_terminal_leaf(&input.program.body.trie_arena, sub_live) == Flag::Lowered {
                    self.cur = par.node;
                    self.cur_facts = tree.node(par.node);
                }
                self.cur_id = sub_live;
                return;
            }
        }
        self.cur_id = live_or_empty(trie_live, wildcard);
    }

    /// Evaluate a `TrieNode::ChildKind` dispatch node.
    #[inline]
    fn step_child_kind_node<T>(
        &mut self,
        tree: &T,
        trie_live: &[BitWord],
        by_kind: &KindLut,
        wildcard: TrieId,
    ) where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        let base = self.field_buf.len();
        tree.children(self.cur, self.field_buf);
        let end = self.field_buf.len();
        let mut pushed_any = Flag::Lowered;
        if base < end {
            let mut cur_gen = self.dedup_gen;
            let mut seen_kinds = KindMask::EMPTY;
            for idx in (base..end).rev() {
                let Some(&child) = self.field_buf.get(idx) else {
                    continue;
                };
                let child_kind = tree.node_kind(child);
                if seen_kinds[child_kind] == Flag::Raised {
                    continue;
                }
                seen_kinds.extend([child_kind]);
                let sub_live = live_or_empty(trie_live, kind_lut_get(by_kind, child_kind));
                if trie_is_empty(sub_live) == Flag::Lowered {
                    if pushed_any == Flag::Lowered {
                        self.push_if_live(trie_live, wildcard);
                        cur_gen = self.advance_gen(cur_gen);
                        pushed_any = Flag::Raised;
                    }
                    self.stack.push(TrieFrame {
                        cur: self.cur,
                        cur_facts: self.cur_facts,
                        id: sub_live,
                        dedup_gen: cur_gen,
                    });
                }
            }
        }
        self.field_buf.truncate(base);
        let retain_cap = FIELD_BUF_RETAIN_CAP.max(base);
        if self.field_buf.capacity() > retain_cap {
            self.field_buf.shrink_to(retain_cap);
        }
        self.cur_id = if pushed_any == Flag::Lowered {
            live_or_empty(trie_live, wildcard)
        } else {
            TRIE_EMPTY
        };
    }

    /// Drive the single canonical explicit-stack cursor loop starting from a verified-live `first_node`.
    ///
    /// Straight-line single-branch steps stay in local cursor variables without touching `self.stack`;
    /// pending sibling branches are pushed only when branching. Invalid or out-of-bounds `TrieId` arena
    /// indices fail loudly with `WalkError::Library`.
    #[inline]
    pub(super) fn run<T>(
        &mut self,
        tree: &T,
        active: ActiveScreenView<'_>,
        input: &TrieDispatchInput<'_, Node>,
        first_node: &TrieNode,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        let arena = &input.program.body.trie_arena;
        let mut node = first_node;
        loop {
            match node {
                TrieNode::Split { key, wildcard } => {
                    self.step_split_node(tree, active.trie_live, input, key, *wildcard)?;
                }
                TrieNode::SingleLeaf {
                    cid,
                    word,
                    bit,
                    gate,
                } => self.step_single_leaf(
                    tree,
                    active,
                    input,
                    &SingleLeafSpec {
                        cid: *cid,
                        word: *word,
                        bit: *bit,
                        gate: *gate,
                    },
                ),
                TrieNode::Leaf(leaf) => self.step_leaf(tree, active, input, leaf),
                TrieNode::ResetToRoot { next } => {
                    self.cur = input.root;
                    self.cur_facts = input.root_facts;
                    self.cur_id = live_or_empty(active.trie_live, *next);
                }
                TrieNode::Field {
                    field,
                    by_kind,
                    any_kind,
                    absent,
                    multi_only,
                    wildcard,
                } => self.step_field_node(
                    tree,
                    arena,
                    active.trie_live,
                    &FieldBranch {
                        field: *field,
                        by_kind,
                        any_kind: *any_kind,
                        absent: *absent,
                        multi_only: *multi_only,
                        wildcard: *wildcard,
                    },
                ),
                TrieNode::Parent {
                    steps,
                    by_kind,
                    wildcard,
                } => {
                    self.step_parent_node(
                        tree,
                        active.trie_live,
                        input,
                        *steps,
                        by_kind,
                        *wildcard,
                    );
                }
                TrieNode::ChildKind { by_kind, wildcard } => {
                    self.step_child_kind_node(tree, active.trie_live, by_kind, *wildcard);
                }
            }
            if trie_is_empty(self.cur_id) == Flag::Raised {
                let PoppedFrame::Frame(frame) = self.stack.pop() else {
                    return Ok(());
                };
                self.cur = frame.cur;
                self.cur_facts = frame.cur_facts;
                self.cur_id = frame.id;
                self.dedup_gen = frame.dedup_gen;
            }
            let Ok(node_idx) = usize::try_from(self.cur_id.0) else {
                self.stack.reset();
                return Err(WalkError::Library);
            };
            let Some(next_node) = arena.get(node_idx) else {
                self.stack.reset();
                return Err(WalkError::Library);
            };
            node = next_node;
        }
    }
}
