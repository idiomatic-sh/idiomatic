//! Field-descent `DispatchTrie` split builder (`TrieNode::Field`).

use super::super::super::constants::MAX_TRIE_ARENA_NODES;
use super::super::super::types::local::DagStepKind;
use super::super::super::types::{
    AbsentFieldEdge, ActiveFieldEdge, BuildCtx, ChildSingleTest, DagPathNode, Entry, FieldPick,
    FieldTargetEdge, NO_DAG_PATH, ProvenEdges, TrieAscent, TrieBuildState, TrieChoice, TrieDepth,
    TrieMask,
};
use super::super::trie_select;
use crate::direct_match::concepts::vm_ir::schema::{EdgeId, TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_ir::trie::{ClauseSet, KindLut, TrieNode};
use crate::direct_match::schema::internal::MAX_VM_REGS;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{FieldCode, Flag, KindBits};
use ryo_plan::pattern_plan::types::{EdgePath, Seal};
use ryo_relations::description::types::FieldMultiplicity;

/// Reports whether two `KindMask` bitsets share no raised bits in O(1) time.
fn kind_masks_disjoint(lhs: KindMask, rhs: KindMask) -> Flag {
    let lhs_words = lhs.as_ref();
    let rhs_words = rhs.as_ref();
    let overlap = (lhs_words[0] & rhs_words[0])
        | (lhs_words[1] & rhs_words[1])
        | (lhs_words[2] & rhs_words[2])
        | (lhs_words[3] & rhs_words[3])
        | (lhs_words[4] & rhs_words[4])
        | (lhs_words[5] & rhs_words[5])
        | (lhs_words[6] & rhs_words[6])
        | (lhs_words[7] & rhs_words[7])
        | (lhs_words[8] & rhs_words[8])
        | (lhs_words[9] & rhs_words[9])
        | (lhs_words[10] & rhs_words[10])
        | (lhs_words[11] & rhs_words[11])
        | (lhs_words[12] & rhs_words[12])
        | (lhs_words[13] & rhs_words[13])
        | (lhs_words[14] & rhs_words[14])
        | (lhs_words[15] & rhs_words[15]);
    if overlap == 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Buckets produced by partitioning entries along a selected field edge.
struct FieldPartition<'a> {
    /// Direct narrow-kind field entries indexed by child kind code.
    by_kind: Vec<Vec<Entry<'a>>>,
    /// Bitset of kind codes that have at least one direct entry in `by_kind`.
    occupied_kinds: KindMask,
    /// Through-wrapped field entries with a narrow allowed kind set and precomputed mask.
    through_narrow: Vec<(Entry<'a>, Vec<KindBits>, KindMask)>,
    /// Direct wide-kind field entries.
    any_kind_entries: Vec<Entry<'a>>,
    /// Through-wrapped field entries whose kind set is wide or overlaps direct buckets.
    through_present: Vec<Entry<'a>>,
    /// Entries guarded by `not field(...)`.
    absent_entries: Vec<Entry<'a>>,
    /// Entries requiring multiple distinct children on this field.
    multi_entries: Vec<Entry<'a>>,
    /// Entries unconstrained on this field.
    wildcard: Vec<Entry<'a>>,
}

/// Computes provenance updates when descending into a direct root field edge.
fn root_field_provenance(
    entry: Entry<'_>,
    edge_idx: ryo_language::Count,
    ctx: BuildCtx<'_>,
) -> (ProvenEdges, ActiveFieldEdge) {
    let mut proven_edges = entry.proven_edges;
    let mut active_field = ActiveFieldEdge::None;
    if ctx.depth.0 == 0
        && edge_idx.0 < 64
        && trie_select::is_node_only_target(entry.root, ctx.node_kinds) == Flag::Raised
        && let Some(ed) = entry.root.edges.get(edge_idx.0)
        && matches!(ed.seal, Seal::Exists | Seal::First | Seal::Last)
        && trie_select::is_node_only_target(&ed.target, ctx.node_kinds) == Flag::Raised
        && matches!(ed.through, EdgePath::Direct)
        && ed.target.has_captures == Flag::Lowered
        && ed.target.edges.is_empty()
        && ed.target.requires_after == Flag::Lowered
        && ed.target.requires_before == Flag::Lowered
        && ed.target.field_index_tests.is_empty()
        && (trie_select::is_narrow_kind_set(&ed.target, ctx.max_kind) == Flag::Raised
            || ed.target.kinds.is_empty())
    {
        match trie_select::fields::classify_child_single_test(&ed.target) {
            ChildSingleTest::None => {
                proven_edges = ProvenEdges(proven_edges.0 | (1_u64 << edge_idx.0));
            }
            ChildSingleTest::One(split) => {
                active_field = ActiveFieldEdge::Pending { edge_idx, split };
            }
            ChildSingleTest::Other => {}
        }
    }
    (proven_edges, active_field)
}

/// Partitions `entries` across direct, through-wrapped, absent, multi, and wildcard buckets.
fn partition_field_entries<'a>(
    state: &mut TrieBuildState,
    entries: &[Entry<'a>],
    field: FieldCode,
    field_node_id: TrieId,
    ctx: BuildCtx<'_>,
) -> FieldPartition<'a> {
    let mut part = FieldPartition {
        by_kind: vec![Vec::new(); ctx.max_kind.0],
        occupied_kinds: KindMask::EMPTY,
        through_narrow: Vec::new(),
        any_kind_entries: Vec::new(),
        through_present: Vec::new(),
        absent_entries: Vec::new(),
        multi_entries: Vec::new(),
        wildcard: Vec::new(),
    };
    for &entry in entries {
        if ctx.depth.0 == 0
            && trie_select::fields::requires_multi_field(entry.shape, field, ctx.node_kinds)
                == Flag::Raised
        {
            part.multi_entries.push(entry);
        } else if let FieldTargetEdge::Found { edge_idx, target } =
            trie_select::fields::find_field_target_edge(
                entry.shape,
                field,
                ctx.max_kind,
                ctx.node_kinds,
            )
        {
            let narrow = trie_select::is_narrow_kind_set(target, ctx.max_kind);
            let (proven_edges, active_field) = root_field_provenance(entry, edge_idx, ctx);
            let edge_id = entry
                .shape
                .edges
                .get(edge_idx.0)
                .map_or(EdgeId(0), |ed| ed.id);
            let path_head = if edge_id == EdgeId(0) {
                NO_DAG_PATH
            } else {
                state.push_path(DagPathNode {
                    parent: entry.path_head,
                    trail_idx: ctx.trail_len,
                    src_trail_idx: entry.cur_trail_idx,
                    kind: DagStepKind::FieldEdge {
                        field,
                        edge_id,
                        narrow_kind_checked: narrow,
                        trie_node_idx: field_node_id.0,
                    },
                })
            };
            let next = Entry {
                shape: target,
                proven_edges,
                active_field,
                path_head,
                cur_trail_idx: ctx.trail_len,
                cur_edge_id: edge_id,
                ..entry
            };
            if narrow == Flag::Raised {
                part.occupied_kinds.extend(target.kinds.iter().copied());
                super::push_entry_for_kinds(&mut part.by_kind, &target.kinds, next);
            } else {
                part.any_kind_entries.push(next);
            }
        } else if trie_select::fields::has_absent_field_guard(entry.shape, field) == Flag::Raised {
            let mut proven_edges = entry.proven_edges;
            if ctx.depth.0 == 0
                && trie_select::is_node_only_target(entry.root, ctx.node_kinds) == Flag::Raised
                && let AbsentFieldEdge::Found(edge_idx) =
                    trie_select::fields::find_absent_field_edge(entry.root, field)
                && edge_idx.0 < 64
            {
                proven_edges = ProvenEdges(proven_edges.0 | (1_u64 << edge_idx.0));
            }
            part.absent_entries.push(Entry {
                proven_edges,
                ..entry
            });
        } else if ctx.depth.0 == 0 {
            match trie_select::fields::through_field_allowed_kinds(
                entry.shape,
                field,
                ctx.max_kind,
                ctx.node_kinds,
            ) {
                trie_select::fields::ThroughFieldKinds::Narrow(kinds) => {
                    let kind_mask: KindMask = kinds.iter().copied().collect();
                    part.through_narrow.push((entry, kinds, kind_mask));
                }
                trie_select::fields::ThroughFieldKinds::Any => part.through_present.push(entry),
                trie_select::fields::ThroughFieldKinds::Absent => part.wildcard.push(entry),
            }
        } else {
            part.wildcard.push(entry);
        }
    }
    part
}

impl<'a> FieldPartition<'a> {
    /// Compiles the direct and through-wrapped kind buckets into a unified `KindLut`.
    fn compile_kind_lut(
        &mut self,
        state: &mut TrieBuildState,
        child_ctx: BuildCtx<'_>,
        through_ctx: BuildCtx<'_>,
    ) -> KindLut {
        let mut through_by_kind: Vec<Vec<Entry<'a>>> = vec![Vec::new(); child_ctx.max_kind.0];
        let through_narrow = std::mem::take(&mut self.through_narrow);
        for (entry, kinds, kind_mask) in through_narrow {
            if child_ctx.in_multi_field == Flag::Raised {
                self.wildcard.push(entry);
                continue;
            }
            if kind_masks_disjoint(self.occupied_kinds, kind_mask) == Flag::Raised {
                super::push_entry_for_kinds(&mut through_by_kind, &kinds, entry);
            } else {
                self.through_present.push(entry);
            }
        }
        let by_kind = std::mem::take(&mut self.by_kind);
        let mut pairs: Vec<(u16, TrieId)> =
            Vec::with_capacity(by_kind.len().min(usize::from(u16::MAX)));
        let mut branch_cids = Vec::with_capacity(by_kind.len());
        for (kind_idx, sub) in by_kind.into_iter().enumerate() {
            if sub.is_empty() {
                continue;
            }
            if pairs.len() < usize::from(u16::MAX)
                && let Ok(ku) = u16::try_from(kind_idx)
            {
                for entry in &sub {
                    branch_cids.push(entry.cid.0);
                }
                pairs.push((ku, state.build_node(&sub, child_ctx)));
            } else {
                self.any_kind_entries
                    .extend(sub.into_iter().map(|entry| Entry {
                        path_head: NO_DAG_PATH,
                        ..entry
                    }));
            }
        }
        for (kind_idx, sub) in through_by_kind.into_iter().enumerate() {
            if sub.is_empty() {
                continue;
            }
            if pairs.len() < usize::from(u16::MAX)
                && let Ok(ku) = u16::try_from(kind_idx)
            {
                let next = state.build_node(&sub, through_ctx);
                if next != TRIE_EMPTY {
                    for entry in &sub {
                        branch_cids.push(entry.cid.0);
                    }
                    let wrapped =
                        state.alloc(TrieNode::ResetToRoot { next }, trie_select::live_set(&sub));
                    pairs.push((ku, wrapped));
                }
            } else {
                self.through_present.extend(sub);
            }
        }
        KindLut::from_pairs(pairs, ClauseSet::from(branch_cids))
    }

    /// Compile the `any_kind` branch of `TrieNode::Field`, routing through-wrapped entries to
    /// `wildcard` when inside a multi-valued field or competing with direct `any_kind` entries.
    fn build_any_kind(
        &mut self,
        state: &mut TrieBuildState,
        child_ctx: BuildCtx<'_>,
        through_ctx: BuildCtx<'_>,
    ) -> TrieId {
        if !self.through_present.is_empty()
            && self.any_kind_entries.is_empty()
            && child_ctx.in_multi_field == Flag::Lowered
        {
            let next = state.build_node(&self.through_present, through_ctx);
            if next == TRIE_EMPTY {
                TRIE_EMPTY
            } else {
                state.alloc(
                    TrieNode::ResetToRoot { next },
                    trie_select::live_set(&self.through_present),
                )
            }
        } else {
            self.wildcard.append(&mut self.through_present);
            state.build_node(&self.any_kind_entries, child_ctx)
        }
    }
}

/// Attempts to build a `TrieNode::Field` split node on the highest-scoring unused field.
pub(in super::super) fn build_field_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
) -> TrieChoice {
    if state.arena.len() >= MAX_TRIE_ARENA_NODES || usize::from(ctx.trail_len) >= MAX_VM_REGS {
        return TrieChoice::Unbuilt;
    }
    let FieldPick::Field(field) = trie_select::fields::pick_best_field(
        entries,
        ctx.used_fields,
        ctx.max_kind,
        ctx.node_kinds,
        ctx.ascent,
        ctx.multi_valued_fields,
    ) else {
        return TrieChoice::Unbuilt;
    };
    if ctx.ascent == TrieAscent::AscendedParent
        && ctx.multi_valued_fields.multiplicity(field) == FieldMultiplicity::Multiple
    {
        return TrieChoice::Unbuilt;
    }
    let field_node_id = state.alloc_placeholder(trie_select::live_set(entries));
    if field_node_id == TRIE_EMPTY {
        return TrieChoice::Unbuilt;
    }
    let mut part = partition_field_entries(state, entries, field, field_node_id, ctx);

    let mut next_root_used = ctx.root_used_fields.to_vec();
    if ctx.depth.0 == 0 {
        next_root_used.push(field);
    }
    let child_in_multi = if ctx.in_multi_field == Flag::Raised
        || ctx.multi_valued_fields.multiplicity(field) == FieldMultiplicity::Multiple
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let next_trail_len = ctx.trail_len.saturating_add(1);
    let child_ctx = BuildCtx {
        depth: TrieDepth(ctx.depth.0.saturating_add(1)),
        trail_len: next_trail_len,
        used_mask: TrieMask(0),
        root_used_mask: if ctx.depth.0 == 0 {
            ctx.used_mask
        } else {
            ctx.root_used_mask
        },
        used_fields: &[],
        root_used_fields: &next_root_used,
        used_bytes: &[],
        max_kind: ctx.max_kind,
        node_kinds: ctx.node_kinds,
        multi_valued_fields: ctx.multi_valued_fields,
        binding_target_source: ctx.binding_target_source,
        in_multi_field: child_in_multi,
        ascent: ctx.ascent,
    };
    let mut next_used = ctx.used_fields.to_vec();
    next_used.push(field);
    let fb_ctx = BuildCtx {
        used_fields: &next_used,
        root_used_fields: if ctx.depth.0 == 0 {
            &next_root_used
        } else {
            ctx.root_used_fields
        },
        ..ctx
    };
    let through_ctx = BuildCtx {
        trail_len: next_trail_len,
        ..fb_ctx
    };

    let by_kind_lut = part.compile_kind_lut(state, child_ctx, through_ctx);
    let any_kind = part.build_any_kind(state, child_ctx, through_ctx);
    let absent = state.build_node(&part.absent_entries, fb_ctx);
    let multi_only = state.build_node(&part.multi_entries, fb_ctx);
    let wild_id = state.build_node(&part.wildcard, fb_ctx);
    if !matches!(by_kind_lut, KindLut::Empty)
        || any_kind != TRIE_EMPTY
        || absent != TRIE_EMPTY
        || multi_only != TRIE_EMPTY
    {
        state.set_node(
            field_node_id,
            TrieNode::Field {
                field,
                by_kind: by_kind_lut,
                any_kind,
                absent,
                multi_only,
                wildcard: wild_id,
                stream_children: Flag::Lowered,
            },
        );
        TrieChoice::Built(field_node_id)
    } else {
        state.set_node(field_node_id, TrieNode::ResetToRoot { next: wild_id });
        TrieChoice::Built(wild_id)
    }
}
