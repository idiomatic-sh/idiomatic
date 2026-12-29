//! Single-IR field-descent `DispatchTrie` split builder (`TrieNode::Field`).

use super::super::super::constants::MAX_TRIE_ARENA_NODES;
use super::super::super::types::{
    BuildCtx, CostBucket, Entry, FieldBindNode, FieldPick, FieldScore, TrieAscent, TrieBuildState,
    TrieChoice, TrieDepth, TrieMask,
};
use super::super::dag_ir::{ClauseIr, DagAtom, DagFieldRef, ShapeIr};
use super::super::trie_select;
use super::super::trie_select::fields::ThroughFieldKinds;
use super::drain::{ActiveShapeIr, AtomBitLookup, active_shape_ir, consume_atom, find_atom_bit};
use crate::direct_match::concepts::vm_ir::schema::{AxisExec, TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_ir::trie::{ClauseSet, KindLut, TrieNode};
use crate::direct_match::schema::internal::MAX_VM_REGS;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, FieldCode, Flag, KindBits};
use ryo_plan::pattern_plan::types::{EdgePath, Navigation};
use ryo_relations::description::types::{FieldMultiplicity, MultiValuedFields};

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

/// Rank one candidate `DagFieldRef` child so constrained edges win over bare sibling edges on the same field.
fn dag_field_edge_priority(edge: &DagFieldRef, nodes: &[ShapeIr]) -> (u8, u8, u8, usize, usize) {
    let Some(child_ir) = nodes.get(usize::from(edge.child_idx)) else {
        return (0, 0, 0, 0, 0);
    };
    let has_exact = u8::from(child_ir.atoms.iter().any(|atom| {
        matches!(
            atom,
            DagAtom::SourceExact(_) | DagAtom::OpExact(_) | DagAtom::FactExact { .. }
        )
    }));
    let has_atom = u8::from(!child_ir.atoms.is_empty());
    let has_sub = u8::from(!child_ir.dag_fields.is_empty() || !child_ir.vm_shape.edges.is_empty());
    (
        has_exact,
        has_atom,
        has_sub,
        child_ir.atoms.len(),
        child_ir.dag_fields.len(),
    )
}

/// Return the highest-priority unconsumed [`DagFieldRef`] on `shape_ir` matching `field`.
fn find_eligible_dag_field<'a>(
    shape_ir: &'a ShapeIr,
    entry: &Entry<'_>,
    field: FieldCode,
    multi_valued_fields: &MultiValuedFields,
    after_child_kind: Flag,
) -> DagFieldPick<'a> {
    // Never descend from a child field node while that child still has unconsumed DagAtoms
    // (descending overwrites `entry.atoms_rem`, which would drop the child's remaining atoms).
    if entry.node_idx != 0 && entry.atoms_rem != 0 {
        return DagFieldPick::Absent;
    }
    let is_multi = multi_valued_fields.multiplicity(field) == FieldMultiplicity::Multiple;
    if is_multi && (entry.atoms_rem != 0 || entry.root_atoms_rem != 0) {
        return DagFieldPick::Absent;
    }
    let ClauseIr::Node(node_clause) = entry.ir else {
        return DagFieldPick::Absent;
    };
    let mut best: DagFieldPick<'a> = DagFieldPick::Absent;
    let mut best_rank = (0_u8, 0_u8, 0_u8, 0_usize, 0_usize);
    for edge in &shape_ir.dag_fields {
        if edge.field != field {
            continue;
        }
        if (entry.consumed_fields & (1_u64 << edge.child_idx)) != 0 {
            continue;
        }
        if after_child_kind == Flag::Raised && edge.exec == AxisExec::StreamExists {
            continue;
        }
        let rank = dag_field_edge_priority(edge, &node_clause.nodes);
        if matches!(best, DagFieldPick::Absent) || rank > best_rank {
            best = DagFieldPick::Found(edge);
            best_rank = rank;
        }
    }
    best
}

/// Outcome of locating an unconsumed [`DagFieldRef`] for `field`.
enum DagFieldPick<'a> {
    /// No eligible unconsumed field edge for `field`.
    Absent,
    /// Eligible [`DagFieldRef`].
    Found(&'a DagFieldRef),
}

/// Record one candidate field score contribution into `scores`.
fn record_field_score(
    scores: &mut FxHashMap<FieldCode, FieldScore>,
    field: FieldCode,
    has_text: Flag,
    has_tag_or_fb: Flag,
    has_sub: Flag,
) {
    let entry = scores.entry(field).or_insert(FieldScore {
        has_text: CostBucket(0),
        has_tag_or_fb: CostBucket(0),
        has_sub: CostBucket(0),
        count: Count(0),
    });
    if has_text == Flag::Raised {
        entry.has_text = CostBucket(1);
    }
    if has_tag_or_fb == Flag::Raised {
        entry.has_tag_or_fb = CostBucket(1);
    }
    if has_sub == Flag::Raised {
        entry.has_sub = CostBucket(1);
    }
    entry.count.0 += 1;
}

/// Score all eligible candidate fields for one `ShapeIr` entry.
fn score_ir_entry_fields(
    entry: &Entry<'_>,
    shape_ir: &ShapeIr,
    used_fields: &[FieldCode],
    ascent: TrieAscent,
    multi_valued_fields: &MultiValuedFields,
    seen_for_entry: &mut Vec<FieldCode>,
    scores: &mut FxHashMap<FieldCode, FieldScore>,
) {
    let ClauseIr::Node(node_clause) = entry.ir else {
        return;
    };
    if entry.node_idx != 0 && entry.atoms_rem != 0 {
        return;
    }
    for edge in &shape_ir.dag_fields {
        let field = edge.field;
        if used_fields.contains(&field)
            || seen_for_entry.contains(&field)
            || (entry.consumed_fields & (1_u64 << edge.child_idx)) != 0
        {
            continue;
        }
        let is_multi = multi_valued_fields.multiplicity(field) == FieldMultiplicity::Multiple;
        if is_multi
            && (ascent == TrieAscent::AscendedParent
                || entry.atoms_rem != 0
                || entry.root_atoms_rem != 0)
        {
            continue;
        }
        seen_for_entry.push(field);
        let Some(child_ir) = node_clause.nodes.get(usize::from(edge.child_idx)) else {
            continue;
        };
        let has_text = if child_ir.atoms.iter().any(|atom| {
            matches!(
                atom,
                DagAtom::SourceExact(_) | DagAtom::OpExact(_) | DagAtom::FactExact { .. }
            )
        }) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let has_tag_or_fb = if child_ir
            .atoms
            .iter()
            .any(|atom| matches!(atom, DagAtom::Tag(_)))
            || child_ir.hints.first_byte.mask.0 != [u64::MAX; 2]
        {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let has_sub = if !child_ir.dag_fields.is_empty() || !child_ir.vm_shape.edges.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        record_field_score(scores, field, has_text, has_tag_or_fb, has_sub);
    }
    let mut rem = entry.atoms_rem;
    while rem != 0 {
        let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
            break;
        };
        rem &= rem - 1;
        if let Some(DagAtom::AbsentField(field)) = shape_ir.atoms.get(bit)
            && !used_fields.contains(field)
            && !seen_for_entry.contains(field)
        {
            seen_for_entry.push(*field);
            record_field_score(scores, *field, Flag::Lowered, Flag::Lowered, Flag::Lowered);
        }
    }
    for &field in &shape_ir.hints.multi_fields {
        if !used_fields.contains(&field) && !seen_for_entry.contains(&field) {
            seen_for_entry.push(field);
            record_field_score(scores, field, Flag::Lowered, Flag::Lowered, Flag::Lowered);
        }
    }
    for &(field, _) in &shape_ir.hints.through_fields {
        if !used_fields.contains(&field) && !seen_for_entry.contains(&field) {
            seen_for_entry.push(field);
            record_field_score(scores, field, Flag::Lowered, Flag::Lowered, Flag::Lowered);
        }
    }
}

/// Score all eligible candidate fields across `entries` and return the highest-value unused field.
pub(in super::super) fn pick_best_field_for_entries(
    entries: &[Entry<'_>],
    used_fields: &[FieldCode],
    max_kind: Count,
    node_kinds: KindMask,
    ascent: TrieAscent,
    multi_valued_fields: &MultiValuedFields,
) -> FieldPick {
    let mut scores: FxHashMap<FieldCode, FieldScore> = FxHashMap::default();
    let mut seen_for_entry: Vec<FieldCode> = Vec::new();
    for entry in entries {
        seen_for_entry.clear();
        match active_shape_ir(entry) {
            ActiveShapeIr::Ir(shape_ir) => score_ir_entry_fields(
                entry,
                shape_ir,
                used_fields,
                ascent,
                multi_valued_fields,
                &mut seen_for_entry,
                &mut scores,
            ),
            ActiveShapeIr::Raw(shape) => {
                for edge in &shape.edges {
                    if let Navigation::Field(field) = edge.navigation
                        && !used_fields.contains(&field)
                        && !seen_for_entry.contains(&field)
                        && matches!(edge.through, EdgePath::Direct)
                        && trie_select::is_node_only_target(&edge.target, node_kinds)
                            == Flag::Raised
                    {
                        if ascent == TrieAscent::AscendedParent
                            && multi_valued_fields.multiplicity(field)
                                == FieldMultiplicity::Multiple
                        {
                            continue;
                        }
                        if trie_select::is_narrow_kind_set(&edge.target, max_kind) == Flag::Raised
                            || edge.target.kinds.is_empty()
                        {
                            seen_for_entry.push(field);
                            record_field_score(
                                &mut scores,
                                field,
                                Flag::Lowered,
                                Flag::Lowered,
                                Flag::Lowered,
                            );
                        }
                    }
                }
            }
        }
    }
    match scores
        .into_iter()
        .max_by(|(lf, ls), (rf, rs)| ls.cmp(rs).then_with(|| rf.0.cmp(&lf.0)))
    {
        Some((field, _)) => FieldPick::Field(field),
        None => FieldPick::Absent,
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

/// Partition one `ShapeIr` entry into its field bucket inside `part`.
fn partition_ir_field_entry<'a>(
    state: &mut TrieBuildState,
    entry: Entry<'a>,
    shape_ir: &'a ShapeIr,
    field: FieldCode,
    field_node_id: TrieId,
    ctx: BuildCtx<'_>,
    part: &mut FieldPartition<'a>,
) {
    let ClauseIr::Node(node_clause) = entry.ir else {
        part.wildcard.push(entry);
        return;
    };
    if ctx.depth.0 == 0 && shape_ir.hints.multi_fields.contains(&field) {
        part.multi_entries.push(entry);
    } else if let DagFieldPick::Found(dag_edge) = find_eligible_dag_field(
        shape_ir,
        &entry,
        field,
        ctx.multi_valued_fields,
        ctx.after_child_kind,
    ) && let Some(child_ir) = node_clause.nodes.get(usize::from(dag_edge.child_idx))
    {
        let bind_head = state.push_field_bind(FieldBindNode {
            parent: entry.field_bind_head,
            field_node_idx: dag_edge.child_idx,
            trail_idx: ctx.trail_len,
            trie_node_idx: field_node_id.0,
        });
        let next = Entry {
            raw_shape: &child_ir.vm_shape,
            node_idx: dag_edge.child_idx,
            atoms_rem: child_ir.all_atoms_mask(),
            consumed_fields: entry.consumed_fields | (1_u64 << dag_edge.child_idx),
            field_bind_head: bind_head,
            ..entry
        };
        if dag_edge.narrow_kind == Flag::Raised {
            part.occupied_kinds.extend(dag_edge.kinds.iter().copied());
            super::push_entry_for_kinds(&mut part.by_kind, &dag_edge.kinds, next);
        } else {
            part.any_kind_entries.push(next);
        }
    } else if let AtomBitLookup::Bit(bit) = find_atom_bit(shape_ir, entry.atoms_rem, |atom| {
        if matches!(atom, DagAtom::AbsentField(af) if *af == field) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }) {
        part.absent_entries.push(consume_atom(entry, bit));
    } else if ctx.depth.0 == 0
        && let Some((_, through)) = shape_ir
            .hints
            .through_fields
            .iter()
            .find(|(tf, _)| *tf == field)
    {
        match through {
            ThroughFieldKinds::Narrow(kinds) => {
                let kind_mask: KindMask = kinds.iter().copied().collect();
                part.through_narrow.push((entry, kinds.clone(), kind_mask));
            }
            ThroughFieldKinds::Any => part.through_present.push(entry),
            ThroughFieldKinds::Absent => part.wildcard.push(entry),
        }
    } else {
        part.wildcard.push(entry);
    }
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
        match active_shape_ir(&entry) {
            ActiveShapeIr::Ir(shape_ir) => partition_ir_field_entry(
                state,
                entry,
                shape_ir,
                field,
                field_node_id,
                ctx,
                &mut part,
            ),
            ActiveShapeIr::Raw(shape) => {
                if let Some(edge) = shape.edges.iter().find(|ed| {
                    ed.navigation == Navigation::Field(field)
                        && matches!(ed.through, EdgePath::Direct)
                        && super::super::classify::pos_seal(ed.seal) == Flag::Raised
                        && trie_select::is_node_only_target(&ed.target, ctx.node_kinds)
                            == Flag::Raised
                }) {
                    let narrow = trie_select::is_narrow_kind_set(&edge.target, ctx.max_kind);
                    let next = Entry {
                        raw_shape: &edge.target,
                        node_idx: u16::MAX,
                        atoms_rem: 0,
                        ..entry
                    };
                    if narrow == Flag::Raised {
                        part.occupied_kinds
                            .extend(edge.target.kinds.iter().copied());
                        super::push_entry_for_kinds(&mut part.by_kind, &edge.target.kinds, next);
                    } else {
                        part.any_kind_entries.push(next);
                    }
                } else if trie_select::fields::has_absent_field_guard(shape, field) == Flag::Raised
                {
                    part.absent_entries.push(entry);
                } else {
                    part.wildcard.push(entry);
                }
            }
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
                self.any_kind_entries.extend(sub);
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

    /// Compile the `any_kind` branch of `TrieNode::Field`.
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
    let FieldPick::Field(field) = pick_best_field_for_entries(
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
        after_child_kind: ctx.after_child_kind,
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
