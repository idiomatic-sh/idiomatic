//! Explicit-stack cursor traversal for multi-branch and non-root `DispatchTrie` steps.

use super::TrieDispatchState;
use super::gates::{
    SiblingEdgesCache, SingleLeafSpec, admit_leaf_gate, gate_is_trivial, resolve_sib_edges,
};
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
use ryo_language::{FieldCode, Flag, KindBits};

/// Allocate or reuse a non-zero deduplication generation for branching trie traversal.
#[inline]
fn advance_gen(gen_counter: &mut DedupGen, dedup_gen: DedupGen) -> DedupGen {
    if dedup_gen.0 != 0 {
        return dedup_gen;
    }
    let next = gen_counter.0.wrapping_add(1);
    *gen_counter = if next == 0 {
        DedupGen(1)
    } else {
        DedupGen(next)
    };
    *gen_counter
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
        SplitKey::BindingState(table) => table
            .iter()
            .all(|&id| trie_is_live(trie_live, id) == Flag::Lowered),
        SplitKey::BindingAccess(table) => table
            .iter()
            .all(|&id| trie_is_live(trie_live, id) == Flag::Lowered),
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

/// Push a branch onto `stack` when `id` is non-empty and live in `trie_live`.
#[inline]
fn push_if_live<Node>(
    stack: &mut TrieFrameStack<Node>,
    trie_live: &[BitWord],
    cur: Node,
    cur_facts: NodeFacts,
    id: TrieId,
    dedup_gen: DedupGen,
) where
    Node: Copy,
{
    if trie_is_empty(id) == Flag::Lowered && trie_is_live(trie_live, id) == Flag::Raised {
        stack.push(TrieFrame {
            cur,
            cur_facts,
            id,
            dedup_gen,
        });
    }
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
}

/// Emit all admitted clauses from one bitset word of a trie leaf.
#[inline]
fn emit_leaf_word<T>(
    tree: &T,
    active: ActiveScreenView<'_>,
    input: &TrieDispatchInput<'_, T::Node>,
    cursor: &mut DispatchCursor<'_, T::Node>,
    word_idx: u16,
    mask: u64,
    out: &mut Vec<ClauseId>,
) where
    T: SyntaxTreeServicePort,
{
    let Some(&admitted) = active.admitted_bits.get(usize::from(word_idx)) else {
        return;
    };
    let mut live = mask & admitted.0;
    while live != 0 {
        let Ok(bit) = usize::try_from(live.trailing_zeros()) else {
            break;
        };
        live &= live - 1;
        let clause_id = ClauseId((usize::from(word_idx) << 6_u32) | bit);
        let Some(&gate) = input.program.body.fast_gates.get(clause_id.0) else {
            continue;
        };
        if cursor.dedup_gen.0 == 0 && gate_is_trivial(gate) == Flag::Raised {
            out.push(clause_id);
        } else {
            let edges = resolve_sib_edges(tree, input.root, &mut cursor.sib_edges, gate);
            if admit_leaf_gate(
                &mut cursor.state.dispatched_gen,
                &mut cursor.state.gen_epoch,
                edges,
                input,
                clause_id,
                gate,
                cursor.dedup_gen,
            ) == Flag::Raised
            {
                out.push(clause_id);
            }
        }
    }
}

/// Evaluate a `TrieNode::SingleLeaf` node and emit its clause if admitted.
#[inline]
fn step_single_leaf<T>(
    tree: &T,
    active: ActiveScreenView<'_>,
    input: &TrieDispatchInput<'_, T::Node>,
    cursor: &mut DispatchCursor<'_, T::Node>,
    spec: &SingleLeafSpec,
    out: &mut Vec<ClauseId>,
) where
    T: SyntaxTreeServicePort,
{
    if active
        .admitted_bits
        .get(usize::from(spec.word))
        .is_some_and(|admitted| (admitted.0 & spec.bit) != 0)
    {
        let clause_id = ClauseId(usize::from(spec.cid));
        if cursor.dedup_gen.0 == 0 && gate_is_trivial(spec.gate) == Flag::Raised {
            out.push(clause_id);
        } else {
            let edges = resolve_sib_edges(tree, input.root, &mut cursor.sib_edges, spec.gate);
            if admit_leaf_gate(
                &mut cursor.state.dispatched_gen,
                &mut cursor.state.gen_epoch,
                edges,
                input,
                clause_id,
                spec.gate,
                cursor.dedup_gen,
            ) == Flag::Raised
            {
                out.push(clause_id);
            }
        }
    }
    cursor.cur_id = TRIE_EMPTY;
}

/// Evaluate a multi-clause `TrieNode::Leaf` node.
#[inline]
fn step_leaf<T>(
    tree: &T,
    active: ActiveScreenView<'_>,
    input: &TrieDispatchInput<'_, T::Node>,
    cursor: &mut DispatchCursor<'_, T::Node>,
    leaf: &ClauseSet,
    out: &mut Vec<ClauseId>,
) where
    T: SyntaxTreeServicePort,
{
    emit_leaf_word(tree, active, input, cursor, leaf.word0, leaf.mask0, out);
    for &(word_idx, mask) in &leaf.extra {
        emit_leaf_word(tree, active, input, cursor, word_idx, mask, out);
    }
    cursor.cur_id = TRIE_EMPTY;
}

/// Descend into a single resolved field child node, queuing `wildcard` and `any_kind` only when needed.
#[inline]
fn step_single_field_child<T>(
    tree: &T,
    arena: &[TrieNode],
    trie_live: &[BitWord],
    cursor: &mut DispatchCursor<'_, T::Node>,
    child: T::Node,
    branch: &FieldBranch<'_>,
) where
    T: SyntaxTreeServicePort,
{
    let child_kind = tree.node_kind(child);
    let sub_live = live_or_empty(trie_live, kind_lut_get(branch.by_kind, child_kind));
    let any_live = live_or_empty(trie_live, branch.any_kind);
    let has_sub = trie_is_empty(sub_live) == Flag::Lowered;
    let has_any = trie_is_empty(any_live) == Flag::Lowered;
    if has_sub || has_any {
        push_if_live(
            cursor.stack,
            trie_live,
            cursor.cur,
            cursor.cur_facts,
            branch.wildcard,
            cursor.dedup_gen,
        );
        let sub_needs_child = has_sub && is_terminal_leaf(arena, sub_live) == Flag::Lowered;
        let any_needs_child = has_any && is_terminal_leaf(arena, any_live) == Flag::Lowered;
        if sub_needs_child || any_needs_child {
            let child_facts = tree.node(child);
            cursor.cur = child;
            cursor.cur_facts = child_facts;
        }
        if has_sub {
            if has_any {
                cursor.stack.push(TrieFrame {
                    cur: cursor.cur,
                    cur_facts: cursor.cur_facts,
                    id: any_live,
                    dedup_gen: cursor.dedup_gen,
                });
            }
            cursor.cur_id = sub_live;
        } else {
            cursor.cur_id = any_live;
        }
    } else {
        cursor.cur_id = live_or_empty(trie_live, branch.wildcard);
    }
}

/// Advance `cursor` for an absent field, avoiding stack push/pop when `absent` is dead.
#[inline]
fn step_absent_field<Node>(
    trie_live: &[BitWord],
    cursor: &mut DispatchCursor<'_, Node>,
    absent: TrieId,
    wildcard: TrieId,
) where
    Node: Copy,
{
    let absent_live = live_or_empty(trie_live, absent);
    if trie_is_empty(absent_live) == Flag::Lowered {
        push_if_live(
            cursor.stack,
            trie_live,
            cursor.cur,
            cursor.cur_facts,
            wildcard,
            cursor.dedup_gen,
        );
        cursor.cur_id = absent_live;
    } else {
        cursor.cur_id = live_or_empty(trie_live, wildcard);
    }
}

/// Fields unpacked from `TrieNode::Field`.
struct FieldBranch<'a> {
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

/// Report whether `id` points to a terminal leaf node (`SingleLeaf` or `Leaf`) that ignores `cursor.cur`.
#[inline]
fn is_terminal_leaf(arena: &[TrieNode], id: TrieId) -> Flag {
    let leaf = usize::try_from(id.0)
        .ok()
        .and_then(|idx| arena.get(idx))
        .is_some_and(|node| matches!(node, TrieNode::SingleLeaf { .. } | TrieNode::Leaf(_)));
    if leaf { Flag::Raised } else { Flag::Lowered }
}

/// Resolve a child-kind lookup branch, deduplicating empty and terminal-leaf kinds.
#[inline]
fn resolve_child_kind_branch(
    arena: &[TrieNode],
    trie_live: &[BitWord],
    by_kind: &KindLut,
    child_kind: KindBits,
    seen_leaf_kinds: &mut KindMask,
) -> (TrieId, Flag) {
    if seen_leaf_kinds[child_kind] == Flag::Raised {
        return (TRIE_EMPTY, Flag::Lowered);
    }
    let sub_live = live_or_empty(trie_live, kind_lut_get(by_kind, child_kind));
    if trie_is_empty(sub_live) == Flag::Raised {
        seen_leaf_kinds.extend([child_kind]);
        return (TRIE_EMPTY, Flag::Lowered);
    }
    if is_terminal_leaf(arena, sub_live) == Flag::Raised {
        seen_leaf_kinds.extend([child_kind]);
        return (sub_live, Flag::Raised);
    }
    (sub_live, Flag::Lowered)
}

/// Push live child branches for a multi-valued field, deduplicating pure terminal leaf branches.
#[inline]
fn step_multi_field_children<T>(
    tree: &T,
    arena: &[TrieNode],
    trie_live: &[BitWord],
    cursor: &mut DispatchCursor<'_, T::Node>,
    branch: &FieldBranch<'_>,
    base: usize,
    end: usize,
) where
    T: SyntaxTreeServicePort,
{
    push_if_live(
        cursor.stack,
        trie_live,
        cursor.cur,
        cursor.cur_facts,
        branch.wildcard,
        cursor.dedup_gen,
    );
    push_if_live(
        cursor.stack,
        trie_live,
        cursor.cur,
        cursor.cur_facts,
        branch.multi_only,
        cursor.dedup_gen,
    );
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
        let cur_gen = advance_gen(&mut cursor.state.node_gen, cursor.dedup_gen);
        if has_any && any_is_leaf == Flag::Raised {
            cursor.stack.push(TrieFrame {
                cur: cursor.cur,
                cur_facts: cursor.cur_facts,
                id: any_live,
                dedup_gen: cur_gen,
            });
        }
        if (has_by_kind == Flag::Raised || any_per_child == Flag::Raised)
            && let Some(children) = cursor.field_buf.get(base..end)
        {
            let mut seen_leaf_kinds = KindMask::EMPTY;
            for &child in children.iter().rev() {
                let (sub_live, sub_is_leaf) = if has_by_kind == Flag::Raised {
                    let child_kind = tree.node_kind(child);
                    resolve_child_kind_branch(
                        arena,
                        trie_live,
                        branch.by_kind,
                        child_kind,
                        &mut seen_leaf_kinds,
                    )
                } else {
                    (TRIE_EMPTY, Flag::Lowered)
                };
                let has_sub = trie_is_empty(sub_live) == Flag::Lowered;
                if !has_sub && any_per_child == Flag::Lowered {
                    continue;
                }
                let (frame_cur, frame_facts) =
                    if any_per_child == Flag::Raised || (has_sub && sub_is_leaf == Flag::Lowered) {
                        (child, tree.node(child))
                    } else {
                        (cursor.cur, cursor.cur_facts)
                    };
                if any_per_child == Flag::Raised {
                    cursor.stack.push(TrieFrame {
                        cur: frame_cur,
                        cur_facts: frame_facts,
                        id: any_live,
                        dedup_gen: cur_gen,
                    });
                }
                if has_sub {
                    cursor.stack.push(TrieFrame {
                        cur: frame_cur,
                        cur_facts: frame_facts,
                        id: sub_live,
                        dedup_gen: cur_gen,
                    });
                }
            }
        }
    }
    cursor.field_buf.truncate(base);
    cursor.cur_id = TRIE_EMPTY;
}

/// Evaluate a `TrieNode::Field` dispatch node.
#[inline]
fn step_field_node<T>(
    tree: &T,
    arena: &[TrieNode],
    trie_live: &[BitWord],
    cursor: &mut DispatchCursor<'_, T::Node>,
    branch: &FieldBranch<'_>,
) where
    T: SyntaxTreeServicePort,
{
    match tree.field_child(cursor.cur, branch.field) {
        FieldChild::Absent => step_absent_field(trie_live, cursor, branch.absent, branch.wildcard),
        FieldChild::Single(child) => {
            step_single_field_child(tree, arena, trie_live, cursor, child, branch);
        }
        FieldChild::Multiple => {
            let base = cursor.field_buf.len();
            tree.field_children(cursor.cur, branch.field, cursor.field_buf);
            let end = cursor.field_buf.len();
            let count = end - base;
            if count == 0 {
                cursor.field_buf.truncate(base);
                step_absent_field(trie_live, cursor, branch.absent, branch.wildcard);
            } else if count == 1 {
                let single = cursor.field_buf.get(base).copied();
                cursor.field_buf.truncate(base);
                if let Some(child) = single {
                    step_single_field_child(tree, arena, trie_live, cursor, child, branch);
                } else {
                    cursor.cur_id = live_or_empty(trie_live, branch.wildcard);
                }
            } else {
                step_multi_field_children(tree, arena, trie_live, cursor, branch, base, end);
            }
        }
    }
}

/// Evaluate a `TrieNode::Parent` dispatch node.
#[inline]
fn step_parent_node<T>(
    tree: &T,
    trie_live: &[BitWord],
    input: &TrieDispatchInput<'_, T::Node>,
    cursor: &mut DispatchCursor<'_, T::Node>,
    steps: u8,
    by_kind: &KindLut,
    wildcard: TrieId,
) where
    T: SyntaxTreeServicePort,
{
    let step_n = usize::from(steps);
    if let Some(anc_idx) = input.ancestors.len().checked_sub(step_n)
        && let Some(&par) = input.ancestors.get(anc_idx)
    {
        let sub_live = live_or_empty(trie_live, kind_lut_get(by_kind, par.kind));
        if trie_is_empty(sub_live) == Flag::Lowered {
            push_if_live(
                cursor.stack,
                trie_live,
                cursor.cur,
                cursor.cur_facts,
                wildcard,
                cursor.dedup_gen,
            );
            if is_terminal_leaf(&input.program.body.trie_arena, sub_live) == Flag::Lowered {
                cursor.cur = par.node;
                cursor.cur_facts = tree.node(par.node);
            }
            cursor.cur_id = sub_live;
            return;
        }
    }
    cursor.cur_id = live_or_empty(trie_live, wildcard);
}

/// Evaluate a `TrieNode::ChildKind` dispatch node.
#[inline]
fn step_child_kind_node<T>(
    tree: &T,
    trie_live: &[BitWord],
    cursor: &mut DispatchCursor<'_, T::Node>,
    by_kind: &KindLut,
    wildcard: TrieId,
) where
    T: SyntaxTreeServicePort,
{
    let base = cursor.field_buf.len();
    tree.children(cursor.cur, cursor.field_buf);
    let end = cursor.field_buf.len();
    let mut pushed_any = Flag::Lowered;
    if base < end
        && let Some(children) = cursor.field_buf.get(base..end)
    {
        let mut cur_gen = cursor.dedup_gen;
        let mut seen_kinds = KindMask::EMPTY;
        for &child in children.iter().rev() {
            let child_kind = tree.node_kind(child);
            if seen_kinds[child_kind] == Flag::Raised {
                continue;
            }
            seen_kinds.extend([child_kind]);
            let sub_live = live_or_empty(trie_live, kind_lut_get(by_kind, child_kind));
            if trie_is_empty(sub_live) == Flag::Lowered {
                if pushed_any == Flag::Lowered {
                    push_if_live(
                        cursor.stack,
                        trie_live,
                        cursor.cur,
                        cursor.cur_facts,
                        wildcard,
                        cursor.dedup_gen,
                    );
                    cur_gen = advance_gen(&mut cursor.state.node_gen, cur_gen);
                    pushed_any = Flag::Raised;
                }
                cursor.stack.push(TrieFrame {
                    cur: cursor.cur,
                    cur_facts: cursor.cur_facts,
                    id: sub_live,
                    dedup_gen: cur_gen,
                });
            }
        }
    }
    cursor.field_buf.truncate(base);
    cursor.cur_id = if pushed_any == Flag::Lowered {
        live_or_empty(trie_live, wildcard)
    } else {
        TRIE_EMPTY
    };
}

/// Execute one trie node step against `cursor`, returning an error on split evaluation failure.
#[inline]
fn step_trie_node<T>(
    tree: &T,
    active: ActiveScreenView<'_>,
    input: &TrieDispatchInput<'_, T::Node>,
    cursor: &mut DispatchCursor<'_, T::Node>,
    node: &TrieNode,
    out: &mut Vec<ClauseId>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    match node {
        TrieNode::SingleLeaf {
            cid,
            word,
            bit,
            gate,
        } => step_single_leaf(
            tree,
            active,
            input,
            cursor,
            &SingleLeafSpec {
                cid: *cid,
                word: *word,
                bit: *bit,
                gate: *gate,
            },
            out,
        ),
        TrieNode::Leaf(leaf) => {
            step_leaf(tree, active, input, cursor, leaf, out);
        }
        TrieNode::ResetToRoot { next } => {
            cursor.cur = input.root;
            cursor.cur_facts = input.root_facts;
            cursor.cur_id = live_or_empty(active.trie_live, *next);
        }
        TrieNode::Split { key, wildcard } => {
            if split_branches_all_dead(active.trie_live, key) == Flag::Raised {
                cursor.cur_id = live_or_empty(active.trie_live, *wildcard);
                return Ok(());
            }
            let sub = lookup_split(tree, input, key, cursor.cur, cursor.cur_facts)?;
            let sub_live = live_or_empty(active.trie_live, sub);
            if trie_is_empty(sub_live) == Flag::Lowered {
                push_if_live(
                    cursor.stack,
                    active.trie_live,
                    cursor.cur,
                    cursor.cur_facts,
                    *wildcard,
                    cursor.dedup_gen,
                );
                cursor.cur_id = sub_live;
            } else {
                cursor.cur_id = live_or_empty(active.trie_live, *wildcard);
            }
        }
        TrieNode::Field {
            field,
            by_kind,
            any_kind,
            absent,
            multi_only,
            wildcard,
        } => step_field_node(
            tree,
            &input.program.body.trie_arena,
            active.trie_live,
            cursor,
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
        } => step_parent_node(
            tree,
            active.trie_live,
            input,
            cursor,
            *steps,
            by_kind,
            *wildcard,
        ),
        TrieNode::ChildKind { by_kind, wildcard } => {
            step_child_kind_node(tree, active.trie_live, cursor, by_kind, *wildcard);
        }
    }
    Ok(())
}

/// Drive the single canonical explicit-stack cursor loop starting from a verified-live `first_node`.
///
/// Straight-line single-branch steps stay in local cursor variables without touching `cursor.stack`;
/// pending sibling branches are pushed only when branching. Invalid or out-of-bounds `TrieId` arena
/// indices fail loudly with `WalkError::Library`.
#[inline]
pub(super) fn run_cursor_loop<T>(
    tree: &T,
    active: ActiveScreenView<'_>,
    input: &TrieDispatchInput<'_, T::Node>,
    first_node: &TrieNode,
    cursor: &mut DispatchCursor<'_, T::Node>,
    out: &mut Vec<ClauseId>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let arena = &input.program.body.trie_arena;
    let mut node = first_node;
    loop {
        if let TrieNode::Split { key, wildcard } = node {
            if split_branches_all_dead(active.trie_live, key) == Flag::Raised {
                cursor.cur_id = live_or_empty(active.trie_live, *wildcard);
            } else {
                let sub = match lookup_split(tree, input, key, cursor.cur, cursor.cur_facts) {
                    Ok(id) => id,
                    Err(err) => {
                        cursor.stack.clear();
                        return Err(err);
                    }
                };
                if trie_is_empty(sub) == Flag::Lowered
                    && trie_is_live(active.trie_live, sub) == Flag::Raised
                {
                    if trie_is_empty(*wildcard) == Flag::Lowered {
                        push_if_live(
                            cursor.stack,
                            active.trie_live,
                            cursor.cur,
                            cursor.cur_facts,
                            *wildcard,
                            cursor.dedup_gen,
                        );
                    }
                    cursor.cur_id = sub;
                } else {
                    cursor.cur_id = live_or_empty(active.trie_live, *wildcard);
                }
            }
        } else if let Err(err) = step_trie_node(tree, active, input, cursor, node, out) {
            cursor.stack.clear();
            return Err(err);
        } else {
            // `step_trie_node` updated `cursor.cur_id`.
        }
        if trie_is_empty(cursor.cur_id) == Flag::Raised {
            let PoppedFrame::Frame(frame) = cursor.stack.pop() else {
                return Ok(());
            };
            cursor.cur = frame.cur;
            cursor.cur_facts = frame.cur_facts;
            cursor.cur_id = frame.id;
            cursor.dedup_gen = frame.dedup_gen;
        }
        let Ok(node_idx) = usize::try_from(cursor.cur_id.0) else {
            cursor.stack.clear();
            return Err(WalkError::Library);
        };
        let Some(next_node) = arena.get(node_idx) else {
            cursor.stack.clear();
            return Err(WalkError::Library);
        };
        node = next_node;
    }
}
