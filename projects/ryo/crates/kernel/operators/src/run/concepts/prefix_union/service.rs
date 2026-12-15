//! Runtime prescreening, lazy stop checks, and materialization for [`MatcherPlan::Union`].

use super::types::{ResolvedUnion, UnionMaterialize};
use crate::compare::types::LiteralWord;
use crate::operator_catalog::concepts::observation::interface::OperationInstruments as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::prefix::types::PrefixMatcherId;
use crate::prepare::concepts::prefix::types::{
    MatcherPlan, PrefixDedup, PrefixMatcher, PrefixOutCol, PrefixPhysicalCol, SyntaxPrefixProgram,
    UnionBranch,
};
use crate::run::concepts::prefix::types::{MatcherEvalStatus, MatcherFileState, PrefixScratch};
use crate::run::concepts::prefix_pattern_eval::interface::PatternEvaluation as _;
use crate::run::types::PrefixPassInput;

use crate::run::concepts::prefix_match::service::PrefixPass;
use crate::run::concepts::prefix_materialize::interface::PrefixTables as _;
use crate::run::concepts::prefix_materialize::service::{
    matcher_child_counts, matcher_hit_stride, slice_for_extent,
};
use crate::run::concepts::prefix_materialize::types::WriteSpec;
use crate::run::concepts::prefix_materialize::types::{HitColumns, ProjectedWord};
use crate::run::concepts::prefix_union::interface::PrefixUnion;
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::writers::service::temporary_writer;
use crate::run::interface::PlanInputs;
use crate::run::types::{
    FieldWords, FileBuffers, NativeExtent, NodeTable, TableHandle, WriterSlot,
};
use crate::steps::types::RelationInput;
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::{
    table::types::{Count, Position},
    table_write::interface::TableWriteServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};
use ryo_tree::tree_read::types::FileSummary;
use ryo_tree::tree_read::types::Presence;

/// Resolve the agreed native extent (`Own` or `Whole`) for one `(elements, edges)` pair.
fn pair_extent(
    rel: RelationInput,
    edges: Option<RelationInput>,
    resolve: &mut impl FnMut(RelationInput) -> NativeExtent,
) -> Option<NativeExtent> {
    match (resolve(rel), edges.map(resolve)) {
        (NativeExtent::Own, None | Some(NativeExtent::Own)) => Some(NativeExtent::Own),
        (NativeExtent::Whole, None | Some(NativeExtent::Whole)) => Some(NativeExtent::Whole),
        (
            NativeExtent::Filled | NativeExtent::Own | NativeExtent::Whole,
            None | Some(NativeExtent::Filled | NativeExtent::Own | NativeExtent::Whole),
        ) => None,
    }
}

/// Resolve the agreed [`NativeExtent`] (`Own` or `Whole`) across one matcher (including `Union` branches).
pub(crate) fn resolve_matcher_extent(
    prefix: &SyntaxPrefixProgram,
    matcher: &PrefixMatcher,
    resolve: &mut impl FnMut(RelationInput) -> NativeExtent,
) -> Option<NativeExtent> {
    match &matcher.plan {
        MatcherPlan::SingleNode { .. } | MatcherPlan::TreePattern(_) => {
            pair_extent(matcher.relation, matcher.edges_relation, resolve)
        }
        MatcherPlan::Union(branches) => {
            let mut agreed: Option<NativeExtent> = None;
            for branch in branches {
                let sub = prefix
                    .matchers
                    .get(usize::try_from(branch.matcher.0).unwrap_or(usize::MAX))?;
                let ext = pair_extent(sub.relation, sub.edges_relation, resolve)?;
                if let Some(prev) = agreed {
                    let same = matches!(
                        (prev, ext),
                        (NativeExtent::Own, NativeExtent::Own)
                            | (NativeExtent::Whole, NativeExtent::Whole)
                    );
                    if !same {
                        return None;
                    }
                } else {
                    agreed = Some(ext);
                }
            }
            agreed
        }
    }
}

/// Settle active `Union` matchers after single-node and pattern prescreening.
pub(crate) fn prescreen_union_matchers(program: &SyntaxPrefixProgram, scratch: &mut PrefixScratch) {
    if scratch.union_active.is_empty() {
        return;
    }
    let active = std::mem::take(&mut scratch.union_active);
    for &mid in &active {
        let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
        let (Some(matcher), Some(&state)) = (program.matchers.get(idx), scratch.states.get(idx))
        else {
            continue;
        };
        let MatcherPlan::Union(branches) = &matcher.plan else {
            continue;
        };
        let empty_status = match state.status {
            MatcherEvalStatus::PendingOwn => MatcherEvalStatus::EmptyOwn,
            MatcherEvalStatus::PendingWhole => MatcherEvalStatus::EmptyWhole,
            MatcherEvalStatus::Unevaluated
            | MatcherEvalStatus::Fallback
            | MatcherEvalStatus::EmptyOwn
            | MatcherEvalStatus::EmptyWhole
            | MatcherEvalStatus::HitsOwn
            | MatcherEvalStatus::HitsWhole
            | MatcherEvalStatus::MultiOwn
            | MatcherEvalStatus::MultiWhole
            | MatcherEvalStatus::AllKindsOwn
            | MatcherEvalStatus::AllKindsWhole => continue,
        };
        let mut any_fallback = false;
        let mut all_empty = true;
        for branch in branches {
            let b_idx = usize::try_from(branch.matcher.0).unwrap_or(usize::MAX);
            let Some(&b_state) = scratch.states.get(b_idx) else {
                any_fallback = true;
                break;
            };
            if b_state.epoch != scratch.file_epoch
                || matches!(
                    b_state.status,
                    MatcherEvalStatus::Unevaluated | MatcherEvalStatus::Fallback
                )
            {
                any_fallback = true;
                break;
            }
            if b_state.status != empty_status {
                all_empty = false;
            }
        }
        if let Some(slot) = scratch.states.get_mut(idx) {
            if any_fallback {
                slot.status = MatcherEvalStatus::Fallback;
            } else if all_empty {
                slot.status = empty_status;
            } else {
                // Keep Pending* until demanded or resolved by lazy stop check.
            }
        }
    }
    scratch.union_active = active;
    scratch.union_active.clear();
}

/// Collect visible positions matching any kind in `required_kinds` for an `AllKinds*` union branch.
fn collect_kind_positions<S>(
    required_kinds: &[LiteralWord],
    extent: NativeExtent,
    inputs: &impl PlanInputs<S>,
) -> Vec<Position>
where
    S: Tables,
{
    let tree = inputs.tree();
    let kind_words = inputs.kind_words();
    let own_end = FileSummary::from(tree).own_end;
    let has_embedded = if usize::try_from(u32::from(own_end)).unwrap_or(usize::MAX)
        < usize::from(FileSummary::from(tree).elements)
    {
        Presence::Present
    } else {
        Presence::Absent
    };
    let mut positions: Vec<Position> = Vec::new();
    let mut non_empty_slices = 0_usize;
    for (code_idx, &word) in kind_words.iter().enumerate() {
        if required_kinds
            .binary_search(&LiteralWord(u64::from(word)))
            .is_ok()
            && let Ok(code) = u16::try_from(code_idx)
        {
            let slice = slice_for_extent(
                &tree[ryo_tree::tree_read::types::KindBits::from(code)],
                extent,
                own_end,
                has_embedded,
            );
            if !slice.is_empty() {
                non_empty_slices += 1;
                positions.extend_from_slice(slice);
            }
        }
    }
    if non_empty_slices > 1 {
        positions.sort_unstable();
        positions.dedup();
    }
    positions
}

/// Build the per-branch [`WriteSpec`] for one union branch.
fn branch_write_spec<'a>(
    ctx: &'a UnionMaterialize<'a>,
    shape: &'a ryo_table::table::schema::Shape,
    branch: &'a UnionBranch,
    sub_matcher: &'a PrefixMatcher,
) -> WriteSpec<'a> {
    let output_has_text = branch
        .output
        .iter()
        .any(|col| matches!(col, PrefixOutCol::Tree(_, PrefixPhysicalCol::Text)));
    let single_reads_base_text = match &sub_matcher.plan {
        MatcherPlan::SingleNode {
            reads_base_text, ..
        } => *reads_base_text,
        MatcherPlan::TreePattern(_) | MatcherPlan::Union(_) => Presence::Absent,
    };
    WriteSpec {
        program: &ctx.program.as_ref().prefix,
        node: ctx.node,
        shape,
        output: &branch.output,
        child_counts: matcher_child_counts(sub_matcher),
        stride: matcher_hit_stride(sub_matcher),
        dedup: PrefixDedup::Distinct,
        validate_base_text: if single_reads_base_text == Presence::Present && !output_has_text {
            Presence::Present
        } else {
            Presence::Absent
        },
        extent: ctx.extent,
        file: ctx.file,
    }
}

/// Resolve the tuple slice (borrowed from `hit_positions` or collected into `scratch`) for one union branch.
fn branch_positions<'a, S>(
    sub_matcher: &PrefixMatcher,
    state: MatcherFileState,
    extent: NativeExtent,
    hit_positions: &'a [Position],
    inputs: &impl PlanInputs<S>,
    scratch: &'a mut Vec<Position>,
) -> &'a [Position]
where
    S: Tables,
{
    match state.status {
        MatcherEvalStatus::HitsOwn | MatcherEvalStatus::HitsWhole => {
            let start = usize::try_from(state.hit_start.0).unwrap_or(0);
            let end = usize::try_from(state.hit_end.0).unwrap_or(0);
            hit_positions.get(start..end).unwrap_or_default()
        }
        MatcherEvalStatus::AllKindsOwn | MatcherEvalStatus::AllKindsWhole => {
            let MatcherPlan::SingleNode { required_kinds, .. } = &sub_matcher.plan else {
                return &[];
            };
            *scratch = collect_kind_positions(required_kinds, extent, inputs);
            scratch.as_slice()
        }
        MatcherEvalStatus::Unevaluated
        | MatcherEvalStatus::Fallback
        | MatcherEvalStatus::EmptyOwn
        | MatcherEvalStatus::EmptyWhole
        | MatcherEvalStatus::MultiOwn
        | MatcherEvalStatus::MultiWhole
        | MatcherEvalStatus::PendingOwn
        | MatcherEvalStatus::PendingWhole => &[],
    }
}

/// A sole source with distinct hits can bypass the intermediate deduplication table.
fn unique_branch(resolved: &ResolvedUnion) -> Presence {
    if usize::from(resolved.non_empty_count) == 1 && resolved.single_dedup == PrefixDedup::None {
        Presence::Present
    } else {
        Presence::Absent
    }
}

impl<I: instrumentation::Instruments, T: ryo_tree::tree_lookup::interface::TreeLookupServicePort>
    PrefixUnion for PrefixPass<'_, I, T>
{
    /// Resolve all pending branch matchers of a union node, returning `None` if any branch falls back.
    fn resolve_union_branches<S>(
        &self,
        ctx: &UnionMaterialize<'_>,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Option<ResolvedUnion>
    where
        S: Tables,
    {
        let prefix = &ctx.program.as_ref().prefix;
        let mut states: Vec<MatcherFileState> = Vec::with_capacity(ctx.branches.len());
        let mut non_empty_count = 0_usize;
        let mut single_dedup = PrefixDedup::Distinct;
        for branch in ctx.branches {
            let b_mid = usize::try_from(branch.matcher.0).unwrap_or(usize::MAX);
            let initial = {
                let scratch = buffers.scratch.prefix_ref()?;
                let &entry = scratch.states.get(b_mid)?;
                if entry.epoch != scratch.file_epoch
                    || scratch.evaluated_fingerprint != prefix.fingerprint
                {
                    return None;
                }
                entry
            };
            let state = self.resolve_pending_state(
                crate::run::concepts::prefix_materialize::types::PendingMatcher {
                    program: &ctx.program.as_ref().prefix,
                    matcher_id: branch.matcher,
                },
                ctx.extent,
                initial,
                buffers,
                inputs,
                resources,
            )?;
            match (state.status, ctx.extent) {
                (MatcherEvalStatus::EmptyOwn, NativeExtent::Own)
                | (MatcherEvalStatus::EmptyWhole, NativeExtent::Whole) => {}
                (
                    MatcherEvalStatus::HitsOwn | MatcherEvalStatus::AllKindsOwn,
                    NativeExtent::Own,
                )
                | (
                    MatcherEvalStatus::HitsWhole | MatcherEvalStatus::AllKindsWhole,
                    NativeExtent::Whole,
                ) => {
                    non_empty_count += 1;
                    single_dedup = branch.dedup;
                }
                (
                    MatcherEvalStatus::Unevaluated
                    | MatcherEvalStatus::Fallback
                    | MatcherEvalStatus::EmptyOwn
                    | MatcherEvalStatus::EmptyWhole
                    | MatcherEvalStatus::HitsOwn
                    | MatcherEvalStatus::HitsWhole
                    | MatcherEvalStatus::MultiOwn
                    | MatcherEvalStatus::MultiWhole
                    | MatcherEvalStatus::AllKindsOwn
                    | MatcherEvalStatus::AllKindsWhole
                    | MatcherEvalStatus::PendingOwn
                    | MatcherEvalStatus::PendingWhole,
                    NativeExtent::Filled | NativeExtent::Own | NativeExtent::Whole,
                ) => return None,
            }
            states.push(state);
        }
        Some(ResolvedUnion {
            states,
            non_empty_count: Count::from(non_empty_count),
            single_dedup,
        })
    }

    /// Finalize a raw union table, releasing on error/empty and deduplicating only when needed.
    fn finish_union_table<S>(
        &self,
        ctx: &UnionMaterialize<'_>,
        shape: &ryo_table::table::schema::Shape,
        buffers: &mut FileBuffers<S>,
        raw_table: S::Table,
        rows_emitted: Result<Count, OperatorFault>,
        skip_dedup: Presence,
    ) -> Result<NodeTable<TableHandle<S::Table>>, OperatorFault>
    where
        S: Tables,
    {
        let count = match rows_emitted {
            Ok(count) => usize::from(count),
            Err(fault) => {
                buffers.store.release(raw_table);
                return Err(fault);
            }
        };
        if count == 0 {
            buffers.store.release(raw_table);
            return Ok(NodeTable::Empty);
        }
        if skip_dedup == Presence::Present || count == 1 {
            return Ok(NodeTable::Materialized(TableHandle::Owned(raw_table)));
        }
        let dedup_spec = WriteSpec {
            program: &ctx.program.as_ref().prefix,
            node: ctx.node,
            shape,
            output: ctx
                .branches
                .first()
                .map_or(&[][..], |branch| branch.output.as_ref()),
            child_counts: &[],
            stride: Count::from(1_usize),
            dedup: PrefixDedup::Distinct,
            validate_base_text: Presence::Absent,
            extent: ctx.extent,
            file: ctx.file,
        };
        self.deduplicate_table(buffers, &dedup_spec, raw_table, count.into())
    }
    /// Resolve and materialize a [`MatcherPlan::Union`] node across all branches with full fault parity.
    fn materialize_union<S>(
        &self,
        ctx: &UnionMaterialize<'_>,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<Option<NodeTable<TableHandle<S::Table>>>, OperatorFault>
    where
        S: Tables,
    {
        let Some(resolved) = self.resolve_union_branches(ctx, buffers, inputs, resources) else {
            return Ok(None);
        };
        if usize::from(resolved.non_empty_count) == 0 {
            return Ok(Some(NodeTable::Empty));
        }
        self.operation_observer().measure_result(
            concat!(module_path!(), stringify!(::materialize_union)).into(),
            || {
                let skip_dedup = unique_branch(&resolved);
                let bound = crate::prepare::service::bound_node(ctx.program, ctx.node);
                let prefix = &ctx.program.as_ref().prefix;

                let slot = if skip_dedup == Presence::Present {
                    WriterSlot::Output(ctx.node)
                } else {
                    WriterSlot::Source
                };
                let mut out = temporary_writer(buffers, slot, &bound.shape, 0_usize.into())?;
                let mut fields: Vec<_> =
                    std::iter::repeat_with(|| TableFillServicePort::take(&mut out))
                        .take(bound.shape.as_ref().len())
                        .collect();
                let mut rows_emitted = 0_usize;
                let mut kind_scratch: Vec<Position> = Vec::new();
                let hit_positions = std::mem::take(&mut buffers.scratch.prefix_mut().hit_positions);

                let columns = HitColumns {
                    tree: inputs.tree(),
                    kind_words: inputs.kind_words(),
                    text_kinds: inputs.text_kinds(),
                    field_words: match inputs.field_words() {
                        FieldWords::Fixed(words) | FieldWords::File(words) => words,
                    },
                };
                let written = (|| -> Result<(), OperatorFault> {
                    for (branch, &state) in ctx.branches.iter().zip(&resolved.states) {
                        let b_mid = usize::try_from(branch.matcher.0).unwrap_or(usize::MAX);
                        let Some(sub_matcher) = prefix.matchers.get(b_mid) else {
                            continue;
                        };
                        let spec = branch_write_spec(ctx, &bound.shape, branch, sub_matcher);
                        let stride = usize::from(spec.stride);
                        if stride == 0 {
                            continue;
                        }
                        let tuples = branch_positions(
                            sub_matcher,
                            state,
                            ctx.extent,
                            &hit_positions,
                            inputs,
                            &mut kind_scratch,
                        );
                        for tuple in tuples.chunks_exact(stride) {
                            self.validate_hit(&spec, tuple, &columns, resources.source())?;
                            if fields.is_empty() {
                                out.row(&[]);
                            } else {
                                for (field, &col) in fields.iter_mut().zip(spec.output) {
                                    let source = resources.source();
                                    let spelling = &mut buffers.scratch.spelling;
                                    let value = self.project_hit(
                                        &spec, col, tuple, &columns, source, spelling,
                                    )?;
                                    field.push(match value {
                                        ProjectedWord::Ready(word) => word,
                                        ProjectedWord::Text(text) => {
                                            u64::from(u32::from(resources.intern_word(text))).into()
                                        }
                                    });
                                }
                            }
                            rows_emitted += 1;
                        }
                    }
                    Ok(())
                })();
                buffers.scratch.prefix_mut().hit_positions = hit_positions;
                for mut field in fields {
                    if written.is_err() {
                        field.clear();
                    }
                    TableFillServicePort::column(&mut out, field);
                }
                let raw_table = out.finish();
                self.finish_union_table(
                    ctx,
                    &bound.shape,
                    buffers,
                    raw_table,
                    written.map(|()| Count::from(rows_emitted)),
                    skip_dedup,
                )
                .map(Some)
            },
        )
    }
}

impl<I: instrumentation::Instruments, T: ryo_tree::tree_lookup::interface::TreeLookupServicePort>
    super::interface::PendingUnion for PrefixPass<'_, I, T>
{
    /// Lazily resolve `Pending*` branches of a `Union` matcher inside `StopsService::known`,
    /// short-circuiting immediately as soon as any branch proves non-empty or falls back.
    fn eval_pending_union(
        &self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_>,
        budget: Option<Count>,
        scratch: &mut PrefixScratch,
    ) {
        let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
        let (Some(matcher), Some(&state)) = (program.matchers.get(idx), scratch.states.get(idx))
        else {
            return;
        };
        let MatcherPlan::Union(branches) = &matcher.plan else {
            return;
        };
        let (pending_status, empty_status) = match state.status {
            MatcherEvalStatus::PendingOwn => {
                (MatcherEvalStatus::PendingOwn, MatcherEvalStatus::EmptyOwn)
            }
            MatcherEvalStatus::PendingWhole => (
                MatcherEvalStatus::PendingWhole,
                MatcherEvalStatus::EmptyWhole,
            ),
            MatcherEvalStatus::Unevaluated
            | MatcherEvalStatus::Fallback
            | MatcherEvalStatus::EmptyOwn
            | MatcherEvalStatus::EmptyWhole
            | MatcherEvalStatus::HitsOwn
            | MatcherEvalStatus::HitsWhole
            | MatcherEvalStatus::MultiOwn
            | MatcherEvalStatus::MultiWhole
            | MatcherEvalStatus::AllKindsOwn
            | MatcherEvalStatus::AllKindsWhole => return,
        };
        // O(branches) fast check: if any branch is already non-empty or fallback, union cannot be empty.
        for branch in branches {
            let b_idx = usize::try_from(branch.matcher.0).unwrap_or(usize::MAX);
            let Some(&b_state) = scratch.states.get(b_idx) else {
                if let Some(slot) = scratch.states.get_mut(idx) {
                    slot.status = MatcherEvalStatus::Fallback;
                }
                return;
            };
            if b_state.epoch != scratch.file_epoch
                || matches!(
                    b_state.status,
                    MatcherEvalStatus::Unevaluated | MatcherEvalStatus::Fallback
                )
            {
                if let Some(slot) = scratch.states.get_mut(idx) {
                    slot.status = MatcherEvalStatus::Fallback;
                }
                return;
            }
            if b_state.status != empty_status && b_state.status != pending_status {
                return;
            }
        }
        // Evaluate pending branches one at a time, bailing immediately on the first non-empty/fallback hit.
        let mut all_empty = true;
        for branch in branches {
            let b_idx = usize::try_from(branch.matcher.0).unwrap_or(usize::MAX);
            if scratch.states.get(b_idx).map(|st| st.status) == Some(pending_status) {
                self.eval_pending_matcher(program, branch.matcher, input, budget, scratch);
            }
            let Some(&b_state) = scratch.states.get(b_idx) else {
                if let Some(slot) = scratch.states.get_mut(idx) {
                    slot.status = MatcherEvalStatus::Fallback;
                }
                return;
            };
            if b_state.epoch != scratch.file_epoch
                || matches!(
                    b_state.status,
                    MatcherEvalStatus::Unevaluated | MatcherEvalStatus::Fallback
                )
            {
                if let Some(slot) = scratch.states.get_mut(idx) {
                    slot.status = MatcherEvalStatus::Fallback;
                }
                return;
            }
            if b_state.status != empty_status {
                all_empty = false;
                break;
            }
        }
        if all_empty && let Some(slot) = scratch.states.get_mut(idx) {
            slot.status = empty_status;
        }
    }
}
