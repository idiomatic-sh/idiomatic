//! Single-IR field-descent `DispatchTrie` split planner (`TrieNode::Field`).

use super::{classify, trie_select, trie_select_fields, trie_splits_drain};
use crate::direct_match::concepts::compiler_dag_ir::schema::{
    DagAtom, DagFieldEdge, ShapeIr, ThroughFieldEntry,
};
use crate::direct_match::concepts::compiler_dag_ir::types::{
    AtomBitMask, FieldNodeMask, IrNodeIdx,
};
use crate::direct_match::concepts::compiler_shape::types::{CostBucket, ThroughFieldKinds};
use crate::direct_match::concepts::compiler_trie::constants::{NO_FIELD_BIND, SCRATCH_RETAIN_CAP};
use crate::direct_match::concepts::compiler_trie::schema::{
    BuildCtx, DagFieldPick, Entry, EntryShapeView, FieldBindNode, FieldPartitionWork,
    FieldScoreState, FieldSplitPlan, RawFieldEdgeLookup, ThroughFieldLookup, ThroughNarrowItem,
};
use crate::direct_match::concepts::compiler_trie::types::{
    AtomBitLookup, AtomQuery, EdgeRank, FieldBindIdx, FieldPick, FieldScore, TrieArenaIdx,
    TrieAscent,
};
use crate::direct_match::concepts::program_ir::schema::CompiledShape;
use crate::direct_match::concepts::vm_ir::schema::{AxisExec, TrieId};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, EMPTY_KIND_MASK};
use ryo_language::{Count, FieldCode, Flag};
use ryo_plan::pattern_plan::types::{EdgePath, Navigation};
use ryo_relations::description::types::{FieldMultiplicity, MultiValuedFields};

/// Rank one candidate `DagFieldEdge` child so constrained edges win over bare sibling edges on the same field.
fn dag_field_edge_priority(edge: &DagFieldEdge, nodes: &[ShapeIr]) -> EdgeRank {
    let Some(child_ir) = nodes.get(usize::from(edge.child_idx.0)) else {
        return EdgeRank {
            has_exact: CostBucket(0),
            has_atom: CostBucket(0),
            has_sub: CostBucket(0),
            atom_count: Count(0),
            field_count: Count(0),
        };
    };
    let mut has_exact = CostBucket(0);
    for atom in &child_ir.atoms {
        if matches!(
            atom,
            DagAtom::SourceExact(_) | DagAtom::OpExact(_) | DagAtom::FactExact { .. }
        ) {
            has_exact = CostBucket(1);
            break;
        }
    }
    let has_atom = if child_ir.atoms.is_empty() {
        CostBucket(0)
    } else {
        CostBucket(1)
    };
    let has_sub = if !child_ir.dag_fields.is_empty() || !child_ir.vm_shape.edges.is_empty() {
        CostBucket(1)
    } else {
        CostBucket(0)
    };
    EdgeRank {
        has_exact,
        has_atom,
        has_sub,
        atom_count: Count(child_ir.atoms.len()),
        field_count: Count(child_ir.dag_fields.len()),
    }
}

/// Return the highest-priority unconsumed [`DagFieldEdge`] on `shape_ir` matching `field`.
fn find_eligible_dag_field<'a>(
    shape_ir: &'a ShapeIr,
    node_idx: IrNodeIdx,
    entry: &Entry<'_>,
    field: FieldCode,
    ctx: BuildCtx<'_>,
) -> DagFieldPick<'a> {
    if node_idx != IrNodeIdx(0) && entry.atoms_rem.0 != 0 {
        return DagFieldPick::Absent;
    }
    let is_multi = ctx.multi_valued_fields[field] == FieldMultiplicity::Multiple;
    if is_multi && (entry.atoms_rem.0 != 0 || entry.root_atoms_rem.0 != 0) {
        return DagFieldPick::Absent;
    }
    let mut best = DagFieldPick::Absent;
    let mut best_rank = EdgeRank {
        has_exact: CostBucket(0),
        has_atom: CostBucket(0),
        has_sub: CostBucket(0),
        atom_count: Count(0),
        field_count: Count(0),
    };
    for edge in &shape_ir.dag_fields {
        if edge.field != field
            || (entry.consumed_fields.0 & (1_u64 << edge.child_idx.0)) != 0
            || (ctx.after_child_kind == Flag::Raised && edge.exec == AxisExec::StreamExists)
        {
            continue;
        }
        let rank = dag_field_edge_priority(edge, &entry.ir.nodes);
        if matches!(best, DagFieldPick::Absent) || rank > best_rank {
            best = DagFieldPick::Found(edge);
            best_rank = rank;
        }
    }
    best
}

/// Compute the heuristic score contribution of one `ShapeIr` field child.
fn child_field_score(child_ir: &ShapeIr) -> FieldScore {
    let mut has_text = CostBucket(0);
    let mut has_tag_or_fb = if child_ir.hints.first_byte.mask.0 != [u64::MAX; 2] {
        CostBucket(1)
    } else {
        CostBucket(0)
    };
    for atom in &child_ir.atoms {
        match atom {
            DagAtom::SourceExact(_) | DagAtom::OpExact(_) | DagAtom::FactExact { .. } => {
                has_text = CostBucket(1);
            }
            DagAtom::Tag(_) => {
                has_tag_or_fb = CostBucket(1);
            }
            DagAtom::ScopedGuards(_)
            | DagAtom::SourceNotIn(_)
            | DagAtom::SourcePrefix { .. }
            | DagAtom::SourceRegex { .. }
            | DagAtom::FactZero(_)
            | DagAtom::FactNotIn { .. }
            | DagAtom::FactRegex { .. }
            | DagAtom::ClosedChildScan { .. }
            | DagAtom::ParentKindOnly(_)
            | DagAtom::AbsentField(_) => {}
        }
    }
    let has_sub = if !child_ir.dag_fields.is_empty() || !child_ir.vm_shape.edges.is_empty() {
        CostBucket(1)
    } else {
        CostBucket(0)
    };
    FieldScore {
        has_text,
        has_tag_or_fb,
        has_sub,
        count: Count(1),
    }
}

/// Zero-bonus single-entry field score delta.
const ZERO_FIELD_SCORE: FieldScore = FieldScore {
    has_text: CostBucket(0),
    has_tag_or_fb: CostBucket(0),
    has_sub: CostBucket(0),
    count: Count(1),
};

/// Merge one candidate field score delta into `scores`.
pub(super) fn record_field_score(
    scores: &mut FxHashMap<FieldCode, FieldScore>,
    field: FieldCode,
    delta: FieldScore,
) {
    let entry = scores.entry(field).or_insert(FieldScore {
        has_text: CostBucket(0),
        has_tag_or_fb: CostBucket(0),
        has_sub: CostBucket(0),
        count: Count(0),
    });
    if delta.has_text.0 > entry.has_text.0 {
        entry.has_text = delta.has_text;
    }
    if delta.has_tag_or_fb.0 > entry.has_tag_or_fb.0 {
        entry.has_tag_or_fb = delta.has_tag_or_fb;
    }
    if delta.has_sub.0 > entry.has_sub.0 {
        entry.has_sub = delta.has_sub;
    }
    entry.count.0 += delta.count.0;
}

/// Score all eligible candidate fields for one `ShapeIr` entry.
pub(super) fn score_ir_entry_fields(
    state: &mut FieldScoreState,
    used_fields: &[FieldCode],
    entry: &Entry<'_>,
    node_idx: IrNodeIdx,
    shape_ir: &ShapeIr,
    ascent: TrieAscent,
    multi_valued_fields: &MultiValuedFields,
) {
    if node_idx != IrNodeIdx(0) && entry.atoms_rem.0 != 0 {
        return;
    }
    for edge in &shape_ir.dag_fields {
        let field = edge.field;
        if slice_has_field(used_fields, field) == Flag::Raised
            || (entry.consumed_fields.0 & (1_u64 << edge.child_idx.0)) != 0
        {
            continue;
        }
        let is_multi = multi_valued_fields[field] == FieldMultiplicity::Multiple;
        if is_multi
            && (ascent == TrieAscent::AscendedParent
                || entry.atoms_rem.0 != 0
                || entry.root_atoms_rem.0 != 0)
        {
            continue;
        }
        if !state.seen_for_entry.insert(field) {
            continue;
        }
        if let Some(child_ir) = entry.ir.nodes.get(usize::from(edge.child_idx.0)) {
            record_field_score(&mut state.scores, field, child_field_score(child_ir));
        }
    }
    let mut rem = entry.atoms_rem.0;
    while rem != 0 {
        let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
            break;
        };
        rem &= rem - 1;
        if let Some(DagAtom::AbsentField(field)) = shape_ir.atoms.get(bit)
            && slice_has_field(used_fields, *field) == Flag::Lowered
            && state.seen_for_entry.insert(*field)
        {
            record_field_score(&mut state.scores, *field, ZERO_FIELD_SCORE);
        }
    }
    for &field in &shape_ir.hints.multi_fields {
        if slice_has_field(used_fields, field) == Flag::Lowered
            && state.seen_for_entry.insert(field)
        {
            record_field_score(&mut state.scores, field, ZERO_FIELD_SCORE);
        }
    }
    for entry_tf in &shape_ir.hints.through_fields {
        if slice_has_field(used_fields, entry_tf.field) == Flag::Lowered
            && state.seen_for_entry.insert(entry_tf.field)
        {
            record_field_score(&mut state.scores, entry_tf.field, ZERO_FIELD_SCORE);
        }
    }
}

/// Score all eligible candidate fields for one raw `CompiledShape` entry.
pub(super) fn score_raw_entry_fields(
    state: &mut FieldScoreState,
    used_fields: &[FieldCode],
    shape: &CompiledShape,
    max_kind: Count,
    node_kinds: KindMask,
    ascent: TrieAscent,
    multi_valued_fields: &MultiValuedFields,
) {
    for edge in &shape.edges {
        if let Navigation::Field(field) = edge.navigation
            && slice_has_field(used_fields, field) == Flag::Lowered
            && matches!(edge.through, EdgePath::Direct)
            && trie_select::is_node_only_target(&edge.target, node_kinds) == Flag::Raised
        {
            if ascent == TrieAscent::AscendedParent
                && multi_valued_fields[field] == FieldMultiplicity::Multiple
            {
                continue;
            }
            if (trie_select::is_narrow_kind_set(&edge.target, max_kind) == Flag::Raised
                || edge.target.kinds.is_empty())
                && state.seen_for_entry.insert(field)
            {
                record_field_score(&mut state.scores, field, ZERO_FIELD_SCORE);
            }
        }
    }
}

/// Score all eligible candidate fields across `entries` and return the highest-value unused field.
pub(super) fn pick_best_field_for_entries(
    entries: &[Entry<'_>],
    used_fields: &[FieldCode],
    max_kind: Count,
    node_kinds: KindMask,
    ascent: TrieAscent,
    multi_valued_fields: &MultiValuedFields,
) -> FieldPick {
    let mut state = FieldScoreState {
        seen_for_entry: FxHashSet::with_hasher(FxBuildHasher),
        scores: FxHashMap::with_hasher(FxBuildHasher),
    };
    for entry in entries {
        state.seen_for_entry.clear();
        if state.seen_for_entry.capacity() > SCRATCH_RETAIN_CAP {
            state.seen_for_entry.shrink_to(SCRATCH_RETAIN_CAP);
        }
        match entry.view {
            EntryShapeView::Node {
                idx: node_idx,
                shape: shape_ir,
            } => {
                score_ir_entry_fields(
                    &mut state,
                    used_fields,
                    entry,
                    node_idx,
                    shape_ir,
                    ascent,
                    multi_valued_fields,
                );
            }
            EntryShapeView::AscendedParent(shape) => {
                score_raw_entry_fields(
                    &mut state,
                    used_fields,
                    shape,
                    max_kind,
                    node_kinds,
                    ascent,
                    multi_valued_fields,
                );
            }
        }
    }
    match state
        .scores
        .into_iter()
        .max_by(|(lf, ls), (rf, rs)| ls.cmp(rs).then_with(|| rf.0.cmp(&lf.0)))
    {
        Some((field, _)) => FieldPick::Field(field),
        None => FieldPick::Absent,
    }
}

/// Reports whether `fields` contains `target`.
fn slice_has_field(fields: &[FieldCode], target: FieldCode) -> Flag {
    for &item in fields {
        if item == target {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Finds a `ThroughFieldEntry` matching `target`.
fn find_through_field<'a>(
    entries: &'a [ThroughFieldEntry],
    target: FieldCode,
) -> ThroughFieldLookup<'a> {
    for item in entries {
        if item.field == target {
            return ThroughFieldLookup::Found(&item.kinds);
        }
    }
    ThroughFieldLookup::Absent
}

/// Finds the first direct positive node-only raw field edge matching `field`.
fn find_raw_field_edge<'a>(
    shape: &'a CompiledShape,
    field: FieldCode,
    node_kinds: KindMask,
) -> RawFieldEdgeLookup<'a> {
    for ed in &shape.edges {
        if ed.navigation == Navigation::Field(field)
            && matches!(ed.through, EdgePath::Direct)
            && classify::pos_seal(ed.seal) == Flag::Raised
            && trie_select::is_node_only_target(&ed.target, node_kinds) == Flag::Raised
        {
            return RawFieldEdgeLookup::Found(ed);
        }
    }
    RawFieldEdgeLookup::Absent
}

/// Partition one `ShapeIr` entry into `work`.
pub(super) fn push_ir_field_entry<'a>(
    work: &mut FieldPartitionWork<'a>,
    entry: Entry<'a>,
    node_idx: IrNodeIdx,
    shape_ir: &'a ShapeIr,
    field: FieldCode,
    field_node_id: TrieId,
    ctx: BuildCtx<'_>,
) {
    if ctx.depth.0 == 0 && slice_has_field(&shape_ir.hints.multi_fields, field) == Flag::Raised {
        work.multi_entries.push(entry);
    } else if let DagFieldPick::Found(dag_edge) =
        find_eligible_dag_field(shape_ir, node_idx, &entry, field, ctx)
        && let Some(child_ir) = entry.ir.nodes.get(usize::from(dag_edge.child_idx.0))
    {
        let bind_head = match u32::try_from(work.new_binds.len()) {
            Ok(offset) if work.base_bind != NO_FIELD_BIND => {
                match work.base_bind.0.checked_add(offset) {
                    Some(idx) if idx != NO_FIELD_BIND.0 => {
                        work.new_binds.push(FieldBindNode {
                            parent: entry.field_bind_head,
                            field_node_idx: dag_edge.child_idx,
                            trail_idx: ctx.trail_len,
                            trie_node_idx: TrieArenaIdx(field_node_id.0),
                        });
                        FieldBindIdx(idx)
                    }
                    Some(_) | None => NO_FIELD_BIND,
                }
            }
            Ok(_) | Err(_) => NO_FIELD_BIND,
        };
        let next = Entry {
            view: EntryShapeView::Node {
                idx: dag_edge.child_idx,
                shape: child_ir,
            },
            atoms_rem: child_ir.all_atoms_mask,
            consumed_fields: FieldNodeMask(
                entry.consumed_fields.0 | (1_u64 << dag_edge.child_idx.0),
            ),
            field_bind_head: bind_head,
            ..entry
        };
        if dag_edge.narrow_kind == Flag::Raised {
            work.occupied_kinds.extend(dag_edge.kinds.iter().copied());
            trie_splits_drain::push_kind_entries(
                &mut work.direct_raw,
                &dag_edge.kinds,
                ctx.max_kind,
                next,
            );
        } else {
            work.any_kind_entries.push(next);
        }
    } else if let AtomBitLookup::Bit(bit) =
        trie_splits_drain::find_atom_bit(shape_ir, entry.atoms_rem, AtomQuery::AbsentField(field))
    {
        work.absent_entries
            .push(trie_splits_drain::consume_atom(entry, bit));
    } else if ctx.depth.0 == 0
        && let ThroughFieldLookup::Found(through) =
            find_through_field(&shape_ir.hints.through_fields, field)
    {
        match through {
            ThroughFieldKinds::Narrow(kinds) => {
                let kind_mask: KindMask = kinds.iter().copied().collect();
                work.through_narrow.push(ThroughNarrowItem {
                    entry,
                    kinds: kinds.as_slice(),
                    kind_mask,
                });
            }
            ThroughFieldKinds::Any => work.through_present.push(entry),
            ThroughFieldKinds::Absent => work.wildcard.push(entry),
        }
    } else {
        work.wildcard.push(entry);
    }
}

/// Partition one ascended-parent `CompiledShape` entry into `work`.
pub(super) fn push_raw_field_entry<'a>(
    work: &mut FieldPartitionWork<'a>,
    entry: Entry<'a>,
    shape: &'a CompiledShape,
    field: FieldCode,
    ctx: BuildCtx<'_>,
) {
    if let RawFieldEdgeLookup::Found(edge) = find_raw_field_edge(shape, field, ctx.node_kinds) {
        let narrow = trie_select::is_narrow_kind_set(&edge.target, ctx.max_kind);
        let next = Entry {
            view: EntryShapeView::AscendedParent(&edge.target),
            atoms_rem: AtomBitMask(0),
            ..entry
        };
        if narrow == Flag::Raised {
            work.occupied_kinds
                .extend(edge.target.kinds.iter().copied());
            trie_splits_drain::push_kind_entries(
                &mut work.direct_raw,
                &edge.target.kinds,
                ctx.max_kind,
                next,
            );
        } else {
            work.any_kind_entries.push(next);
        }
    } else if trie_select_fields::has_absent_field_guard(shape, field) == Flag::Raised {
        work.absent_entries.push(entry);
    } else {
        work.wildcard.push(entry);
    }
}

/// Partition one `ShapeIr` or ascended-parent entry into `work`.
pub(super) fn push_field_partition_entry<'a>(
    work: &mut FieldPartitionWork<'a>,
    entry: Entry<'a>,
    field: FieldCode,
    field_node_id: TrieId,
    ctx: BuildCtx<'_>,
) {
    match entry.view {
        EntryShapeView::Node {
            idx: node_idx,
            shape: shape_ir,
        } => {
            push_ir_field_entry(work, entry, node_idx, shape_ir, field, field_node_id, ctx);
        }
        EntryShapeView::AscendedParent(shape) => {
            push_raw_field_entry(work, entry, shape, field, ctx);
        }
    }
}

/// Purely partition `entries` across direct, through-wrapped, absent, multi, and wildcard buckets.
pub(super) fn partition_field_split<'a>(
    entries: &[Entry<'a>],
    field: FieldCode,
    field_node_id: TrieId,
    base_bind: FieldBindIdx,
    ctx: BuildCtx<'_>,
) -> FieldSplitPlan<'a> {
    let mut work = FieldPartitionWork {
        direct_raw: Vec::new(),
        occupied_kinds: EMPTY_KIND_MASK,
        through_narrow: Vec::new(),
        any_kind_entries: Vec::new(),
        through_present: Vec::new(),
        absent_entries: Vec::new(),
        multi_entries: Vec::new(),
        wildcard: Vec::new(),
        new_binds: Vec::new(),
        base_bind,
    };
    for &entry in entries {
        push_field_partition_entry(&mut work, entry, field, field_node_id, ctx);
    }
    let child_in_multi = if ctx.in_multi_field == Flag::Raised
        || ctx.multi_valued_fields[field] == FieldMultiplicity::Multiple
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let mut through_raw = Vec::with_capacity(work.through_narrow.len());
    for &item in &work.through_narrow {
        if child_in_multi == Flag::Raised {
            work.wildcard.push(item.entry);
        } else if trie_select_fields::kind_masks_disjoint(work.occupied_kinds, item.kind_mask)
            == Flag::Raised
        {
            trie_splits_drain::push_kind_entries(
                &mut through_raw,
                item.kinds,
                ctx.max_kind,
                item.entry,
            );
        } else {
            work.through_present.push(item.entry);
        }
    }
    let mut by_kind = trie_splits_drain::build_kind_buckets_plan(work.direct_raw);
    work.any_kind_entries.append(&mut by_kind.overflow);
    let remaining_budget = usize::from(u16::MAX).saturating_sub(by_kind.groups.len());
    let mut through_by_kind =
        trie_splits_drain::build_kind_buckets_plan_bounded(through_raw, Count(remaining_budget));
    work.through_present.append(&mut through_by_kind.overflow);
    FieldSplitPlan {
        field,
        field_node_id,
        new_binds: work.new_binds,
        by_kind,
        through_by_kind,
        any_kind_entries: work.any_kind_entries,
        through_present: work.through_present,
        absent_entries: work.absent_entries,
        multi_entries: work.multi_entries,
        wildcard: work.wildcard,
        child_in_multi,
    }
}
