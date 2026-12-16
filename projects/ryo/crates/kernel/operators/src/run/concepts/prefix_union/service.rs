//! Runtime prescreening, lazy stop checks, and materialization for [`MatcherPlan::Union`].
use super::types::{ResolvedUnion, UnionMaterialize, UnionState};
use crate::compare::types::LiteralWord;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::types::PrefixResolution;
use crate::prefix::types::{MatcherEvalStatus, MatcherFileState};
use crate::prepare::concepts::prefix::types::{
    MatcherPlan, PrefixDedup, PrefixMatcher, PrefixMatcherId, SyntaxPrefixProgram, UnionBranch,
};
use crate::run::concepts::prefix_materialize::interface::{
    PrefixMaterializeServicePort, PrefixWriterServicePort as _,
};
use crate::run::concepts::prefix_materialize::types::{
    HitColumns, HitLayout, PendingMatcher, VisiblePostings, WriteSpec,
};
use crate::run::concepts::prefix_pattern_eval::interface::{
    PatternFileServicePort as _, PrefixPatternEvalServicePort,
};
use crate::run::concepts::prefix_pattern_eval::types::{AnchorBudget, PatternState};
use crate::run::concepts::prefix_union::interface::{
    PrefixExtentServicePort, PrefixUnionServicePort, PrefixUnionWriterServicePort,
};
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::types::{NativeExtent, NodeTable, PrefixPassInput, WorkerStorage, WriterSlot};
use crate::steps::types::RelationInput;
use instrumentation::Instruments;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{Count, Position};
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::{FileSummary, KindBits, Presence};
use std::borrow::Cow;
use std::ops::Index;

/// Collect visible positions matching any kind in `required_kinds` for an `AllKinds*` union branch.
fn collect_kind_positions(
    required_kinds: &[LiteralWord],
    extent: NativeExtent,
    inputs: &HitColumns<'_>,
) -> Vec<Position> {
    let tree = inputs.tree;
    let kind_words = inputs.kind_words;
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
            let slice =
                VisiblePostings::from((&tree[KindBits::from(code)], extent, own_end, has_embedded))
                    .0;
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
    shape: &'a Shape,
    branch: &'a UnionBranch,
    sub_matcher: &'a PrefixMatcher,
) -> WriteSpec<'a> {
    let layout = HitLayout::from((sub_matcher, branch.output.as_ref()));
    WriteSpec {
        program: &ctx.program.as_ref().prefix,
        node: ctx.node,
        shape,
        output: &branch.output,
        child_counts: layout.child_counts,
        stride: layout.stride,
        dedup: PrefixDedup::Distinct,
        validate_base_text: layout.validate_base_text,
        extent: ctx.extent,
        file: ctx.file,
    }
}

/// Resolve the tuple slice (borrowed from `hit_positions` or collected for all-kind matches) for one union branch.
fn branch_positions<'a>(
    sub_matcher: &PrefixMatcher,
    state: MatcherFileState,
    extent: NativeExtent,
    hit_positions: &'a [Position],
    inputs: &HitColumns<'_>,
) -> Cow<'a, [Position]> {
    match state.status {
        MatcherEvalStatus::HitsOwn | MatcherEvalStatus::HitsWhole => {
            let start = usize::try_from(state.hit_start.0).unwrap_or(0);
            let end = usize::try_from(state.hit_end.0).unwrap_or(0);
            Cow::Borrowed(hit_positions.get(start..end).unwrap_or_default())
        }
        MatcherEvalStatus::AllKindsOwn | MatcherEvalStatus::AllKindsWhole => {
            let MatcherPlan::SingleNode { required_kinds, .. } = &sub_matcher.plan else {
                return Cow::Borrowed(&[]);
            };
            Cow::Owned(collect_kind_positions(required_kinds, extent, inputs))
        }
        MatcherEvalStatus::Unevaluated
        | MatcherEvalStatus::Fallback
        | MatcherEvalStatus::EmptyOwn
        | MatcherEvalStatus::EmptyWhole
        | MatcherEvalStatus::MultiOwn
        | MatcherEvalStatus::MultiWhole
        | MatcherEvalStatus::PendingOwn
        | MatcherEvalStatus::PendingWhole => Cow::Borrowed(&[]),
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

/// Resolves alternative syntax branches.
#[derive(Clone)]
pub(super) struct PrefixUnionService<I, P, U> {
    /// Worker recorder.
    instruments: I,
    /// Evaluation of deferred patterns.
    patterns: P,
    /// Projection and deduplication of resolved hits.
    tables: U,
}
impl<I, P, U> PrefixUnionService<I, P, U>
where
    I: Instruments,
{
    /// Install the recorder and collaborators before any file is scanned.
    pub(super) const fn new(instruments: I, patterns: P, tables: U) -> Self {
        Self {
            instruments,
            patterns,
            tables,
        }
    }
}

impl<I: Instruments, P: PrefixPatternEvalServicePort, U: PrefixMaterializeServicePort>
    PrefixUnionServicePort for PrefixUnionService<I, P, U>
{
    type Extents<F>
        = PrefixExtentService<F>
    where
        F: FnMut(RelationInput) -> NativeExtent;
    /// Settle active `Union` matchers after single-node and pattern prescreening.
    fn prescreen_union_matchers(&self, program: &SyntaxPrefixProgram, outcomes: UnionState<'_>) {
        if outcomes.union_active.is_empty() {
            return;
        }
        let active = std::mem::take(outcomes.union_active);
        for &mid in &active {
            let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
            let (Some(matcher), Some(&state)) =
                (program.matchers.get(idx), outcomes.states.get(idx))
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
                let Some(&b_state) = outcomes.states.get(b_idx) else {
                    any_fallback = true;
                    break;
                };
                if b_state.epoch != outcomes.file_epoch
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
            if let Some(slot) = outcomes.states.get_mut(idx) {
                if any_fallback {
                    slot.status = MatcherEvalStatus::Fallback;
                } else if all_empty {
                    slot.status = empty_status;
                } else {
                    // Keep Pending* until demanded or resolved by lazy stop check.
                }
            }
        }
        *outcomes.union_active = active;
        outcomes.union_active.clear();
    }

    type Writer<'a, S, R>
        = PrefixUnionWriterService<'a, I, U, S, R>
    where
        Self: 'a,
        S: Tables + 'a,
        R: FileResourcesServicePort + 'a;
    /// Lazily resolve `Pending*` branches of a `Union` matcher inside the stop policy,
    /// short-circuiting immediately as soon as any branch proves non-empty or falls back.
    fn eval_pending_union(
        &self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_>,
        budget: Count,
        outcomes: &mut PatternState<'_>,
    ) -> Result<(), OperatorFault> {
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::eval_pending_union)).into(),
            || self.probe_branches(program, mid, input, budget, outcomes),
        )
    }
}

impl<I, P: PrefixPatternEvalServicePort, U> PrefixUnionService<I, P, U> {
    /// Settle a union only when every branch proves empty within the probe budget.
    fn probe_branches(
        &self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_>,
        budget: Count,
        outcomes: &mut PatternState<'_>,
    ) -> Result<(), OperatorFault> {
        let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
        let (Some(matcher), Some(&state)) = (program.matchers.get(idx), outcomes.states.get(idx))
        else {
            return Ok(());
        };
        let MatcherPlan::Union(branches) = &matcher.plan else {
            return Ok(());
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
            | MatcherEvalStatus::AllKindsWhole => return Ok(()),
        };
        // O(branches) fast check: if any branch is already non-empty or fallback, union cannot be empty.
        for branch in branches {
            let b_idx = usize::try_from(branch.matcher.0).unwrap_or(usize::MAX);
            let Some(&b_state) = outcomes.states.get(b_idx) else {
                if let Some(slot) = outcomes.states.get_mut(idx) {
                    slot.status = MatcherEvalStatus::Fallback;
                }
                return Ok(());
            };
            if b_state.epoch != outcomes.file_epoch
                || matches!(
                    b_state.status,
                    MatcherEvalStatus::Unevaluated | MatcherEvalStatus::Fallback
                )
            {
                if let Some(slot) = outcomes.states.get_mut(idx) {
                    slot.status = MatcherEvalStatus::Fallback;
                }
                return Ok(());
            }
            if b_state.status != empty_status && b_state.status != pending_status {
                return Ok(());
            }
        }
        // Evaluate pending branches one at a time, bailing immediately on the first non-empty/fallback hit.
        let mut all_empty = true;
        for branch in branches {
            let b_idx = usize::try_from(branch.matcher.0).unwrap_or(usize::MAX);
            if outcomes.states.get(b_idx).map(|st| st.status) == Some(pending_status) {
                P::File::from((&self.patterns, &mut *outcomes)).eval_pending_matcher(
                    program,
                    branch.matcher,
                    input,
                    AnchorBudget::AtMost(budget),
                )?;
            }
            let Some(&b_state) = outcomes.states.get(b_idx) else {
                if let Some(slot) = outcomes.states.get_mut(idx) {
                    slot.status = MatcherEvalStatus::Fallback;
                }
                return Ok(());
            };
            if b_state.epoch != outcomes.file_epoch
                || matches!(
                    b_state.status,
                    MatcherEvalStatus::Unevaluated | MatcherEvalStatus::Fallback
                )
            {
                if let Some(slot) = outcomes.states.get_mut(idx) {
                    slot.status = MatcherEvalStatus::Fallback;
                }
                return Ok(());
            }
            if b_state.status != empty_status {
                all_empty = false;
                break;
            }
        }
        if all_empty && let Some(slot) = outcomes.states.get_mut(idx) {
            slot.status = empty_status;
        }
        Ok(())
    }
}

impl<'a, I: Instruments, P, U, S, R> From<(&'a PrefixUnionService<I, P, U>, &'a mut S, &'a mut R)>
    for PrefixUnionWriterService<'a, I, U, S, R>
{
    fn from(
        (owner, store, resources): (&'a PrefixUnionService<I, P, U>, &'a mut S, &'a mut R),
    ) -> Self {
        Self::new(&owner.instruments, &owner.tables, store, resources)
    }
}

/// A worker loan scoped to a single file dictionary and table store.
pub(super) struct PrefixUnionWriterService<'a, I, U, S, R> {
    /// Observer already selected for the request.
    instruments: &'a I,
    /// Selected projector for direct branches.
    tables: &'a U,
    /// Table store borrowed from the running worker.
    store: &'a mut S,
    /// Open file and its dictionary.
    resources: &'a mut R,
}
impl<'a, I: Instruments, U, S, R> PrefixUnionWriterService<'a, I, U, S, R> {
    /// Bind the caller's store without taking any retained allocations.
    pub(super) const fn new(
        instruments: &'a I,
        tables: &'a U,
        store: &'a mut S,
        resources: &'a mut R,
    ) -> Self {
        Self {
            instruments,
            tables,
            store,
            resources,
        }
    }
}
impl<I: Instruments, U: PrefixMaterializeServicePort, S: Tables, R: FileResourcesServicePort>
    PrefixUnionWriterServicePort<S> for PrefixUnionWriterService<'_, I, U, S, R>
{
    /// Resolve and materialize a [`MatcherPlan::Union`] node across all branches with full fault parity.
    fn materialize_union(
        &mut self,
        ctx: &UnionMaterialize<'_>,
        buffers: &mut WorkerStorage<S::Table, S::Prepared>,
        inputs: &HitColumns<'_>,
    ) -> Result<PrefixResolution<NodeTable<S::Table>>, OperatorFault> {
        let PrefixResolution::Ready(resolved) =
            self.resolve_union_branches(ctx, buffers, inputs)?
        else {
            return Ok(PrefixResolution::Fallback);
        };
        if usize::from(resolved.non_empty_count) == 0 {
            return Ok(PrefixResolution::Ready(NodeTable::Empty));
        }
        let instruments = self.instruments;
        instruments.measure_result(
            concat!(module_path!(), stringify!(::materialize_union)).into(),
            || {
                let skip_dedup = unique_branch(&resolved);
                let bound = Index::index(ctx.program.as_ref(), ctx.node);
                let prefix = &ctx.program.as_ref().prefix;

                let slot = if skip_dedup == Presence::Present {
                    WriterSlot::Output(ctx.node)
                } else {
                    WriterSlot::Source
                };
                let mut out =
                    self.store
                        .temporary_writer(buffers, slot, &bound.shape, 0_usize.into())?;
                let mut fields: Vec<_> =
                    std::iter::repeat_with(|| TableFillServicePort::take(&mut out))
                        .take(bound.shape.as_ref().len())
                        .collect();
                let mut rows_emitted = 0_usize;
                let hit_positions = std::mem::take(
                    &mut buffers
                        .prefix
                        .get_or_insert_default()
                        .as_mut()
                        .hit_positions,
                );

                let written = (|| -> Result<(), OperatorFault> {
                    let mut writer =
                        U::Writer::from((self.tables, &mut *self.store, &mut *self.resources));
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
                        );
                        for tuple in tuples.chunks_exact(stride) {
                            writer.validate_hit(&spec, tuple, inputs)?;
                            if fields.is_empty() {
                                out.row(&[]);
                            } else {
                                for (field, &col) in fields.iter_mut().zip(spec.output) {
                                    field.push(writer.project_hit(
                                        &spec,
                                        col,
                                        tuple,
                                        inputs,
                                        &mut buffers.spelling,
                                    )?);
                                }
                            }
                            rows_emitted += 1;
                        }
                    }
                    Ok(())
                })();
                buffers
                    .prefix
                    .get_or_insert_default()
                    .as_mut()
                    .hit_positions = hit_positions;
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
                .map(PrefixResolution::Ready)
            },
        )
    }
}
impl<I: Instruments, U: PrefixMaterializeServicePort, S: Tables, R: FileResourcesServicePort>
    PrefixUnionWriterService<'_, I, U, S, R>
{
    /// Resolve all pending branch matchers of a union node, preserving both fallback and selection faults.
    fn resolve_union_branches(
        &mut self,
        ctx: &UnionMaterialize<'_>,
        buffers: &mut WorkerStorage<S::Table, S::Prepared>,
        inputs: &HitColumns<'_>,
    ) -> Result<PrefixResolution<ResolvedUnion>, OperatorFault> {
        let prefix = &ctx.program.as_ref().prefix;
        let mut states: Vec<MatcherFileState> = Vec::with_capacity(ctx.branches.len());
        let mut non_empty_count = 0_usize;
        let mut single_dedup = PrefixDedup::Distinct;
        let mut writer = U::Writer::from((self.tables, &mut *self.store, &mut *self.resources));
        for branch in ctx.branches {
            let b_mid = usize::try_from(branch.matcher.0).unwrap_or(usize::MAX);
            let initial = {
                let Some(scratch) = buffers.prefix.as_deref() else {
                    return Ok(PrefixResolution::Fallback);
                };
                let Some(&entry) = scratch.states.get(b_mid) else {
                    return Ok(PrefixResolution::Fallback);
                };
                if entry.epoch != scratch.file_epoch
                    || scratch.evaluated_fingerprint != prefix.fingerprint
                {
                    return Ok(PrefixResolution::Fallback);
                }
                entry
            };
            let PrefixResolution::Ready(state) = writer.resolve_pending_state(
                PendingMatcher {
                    program: &ctx.program.as_ref().prefix,
                    matcher_id: branch.matcher,
                },
                ctx.extent,
                initial,
                buffers,
                inputs,
            )?
            else {
                return Ok(PrefixResolution::Fallback);
            };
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
                ) => return Ok(PrefixResolution::Fallback),
            }
            states.push(state);
        }
        Ok(PrefixResolution::Ready(ResolvedUnion {
            states,
            non_empty_count: Count::from(non_empty_count),
            single_dedup,
        }))
    }

    /// Finalize a raw union table, releasing on error/empty and deduplicating only when needed.
    fn finish_union_table(
        &mut self,
        ctx: &UnionMaterialize<'_>,
        shape: &Shape,
        buffers: &mut WorkerStorage<S::Table, S::Prepared>,
        raw_table: S::Table,
        rows_emitted: Result<Count, OperatorFault>,
        skip_dedup: Presence,
    ) -> Result<NodeTable<S::Table>, OperatorFault> {
        let count = match rows_emitted {
            Ok(count) => usize::from(count),
            Err(fault) => {
                self.store.release(raw_table);
                return Err(fault);
            }
        };
        if count == 0 {
            self.store.release(raw_table);
            return Ok(NodeTable::Empty);
        }
        if skip_dedup == Presence::Present || count == 1 {
            return Ok(NodeTable::Materialized(raw_table));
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
        U::Writer::from((self.tables, &mut *self.store, &mut *self.resources)).deduplicate_table(
            buffers,
            &dedup_spec,
            raw_table,
            count.into(),
        )
    }
}

/// A single resolver is used throughout the walk over a union's branches.
pub(super) struct PrefixExtentService<F> {
    /// Visibility for each relation in the active file.
    resolve: F,
}
impl<F> From<F> for PrefixExtentService<F> {
    fn from(resolve: F) -> Self {
        Self { resolve }
    }
}
impl<F: FnMut(RelationInput) -> NativeExtent> PrefixExtentServicePort for PrefixExtentService<F> {
    fn resolve_matcher_extent(
        &mut self,
        prefix: &SyntaxPrefixProgram,
        matcher: &PrefixMatcher,
    ) -> PrefixResolution<NativeExtent> {
        let mut pair_extent = |source: &PrefixMatcher| {
            let extent = (self.resolve)(source.relation);
            let edges = source.edges_relation.map(&mut self.resolve);
            match (extent, edges) {
                (NativeExtent::Own, None | Some(NativeExtent::Own)) => {
                    PrefixResolution::Ready(NativeExtent::Own)
                }
                (NativeExtent::Whole, None | Some(NativeExtent::Whole)) => {
                    PrefixResolution::Ready(NativeExtent::Whole)
                }
                _ => PrefixResolution::Fallback,
            }
        };
        match &matcher.plan {
            MatcherPlan::SingleNode { .. } | MatcherPlan::TreePattern(_) => pair_extent(matcher),
            MatcherPlan::Union(branches) => {
                let mut agreed = PrefixResolution::Fallback;
                for branch in branches {
                    let Some(sub) = prefix
                        .matchers
                        .get(usize::try_from(branch.matcher.0).unwrap_or(usize::MAX))
                    else {
                        return PrefixResolution::Fallback;
                    };
                    let PrefixResolution::Ready(extent) = pair_extent(sub) else {
                        return PrefixResolution::Fallback;
                    };
                    if let PrefixResolution::Ready(previous) = agreed
                        && !matches!(
                            (previous, extent),
                            (NativeExtent::Own, NativeExtent::Own)
                                | (NativeExtent::Whole, NativeExtent::Whole)
                        )
                    {
                        return PrefixResolution::Fallback;
                    }
                    agreed = PrefixResolution::Ready(extent);
                }
                agreed
            }
        }
    }
}
