//! Runtime prescreening, lazy stop checks, and materialization for [`MatcherPlan::Union`].
use super::types::{
    BranchHits, PendingBranch, ResolvedBranch, ResolvedUnion, UnionMaterialize, UnionState,
};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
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
    HitColumns, HitLayout, KindPositions, PendingMatcher, WriteSpec,
};
use crate::run::concepts::prefix_pattern_eval::interface::{
    PatternFileServicePort as _, PrefixPatternEvalServicePort,
};
use crate::run::concepts::prefix_pattern_eval::types::{AnchorBudget, PatternState};
use crate::run::concepts::prefix_union::interface::{
    PrefixExtentServicePort, PrefixUnionServicePort, PrefixUnionWriterServicePort,
};
use crate::run::concepts::writer_store::interface::{
    WriterSessionServicePort as _, WriterStoreServicePort,
};
use crate::run::types::{NativeExtent, NodeTable, PrefixPassInput, WriterSlot};
use crate::steps::types::RelationInput;
use instrumentation::Instruments;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{Count, Position};
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Presence;
use std::borrow::Cow;
use std::ops::Index;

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
    inputs: &HitColumns<'a>,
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
            KindPositions::from((required_kinds.as_ref(), extent, inputs)).0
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
    type Kit = I;
    fn observer(&self) -> &I {
        &self.instruments
    }
    type Extents<F>
        = F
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
        = PrefixUnionWriterService<'a, I, Self, S, R>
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

impl<'a, I: Instruments, A: PrefixUnionServicePort<Kit = I>, S: Tables, R>
    From<(&'a A, FrameLoan<'a, S>, &'a mut R)> for PrefixUnionWriterService<'a, I, A, S, R>
{
    fn from((owner, frame, resources): (&'a A, FrameLoan<'a, S>, &'a mut R)) -> Self {
        Self::new(owner.observer(), owner, frame, resources)
    }
}

/// A worker loan scoped to a single file dictionary and table store.
pub(super) struct PrefixUnionWriterService<'a, I, A, S: Tables, R> {
    /// Observer already selected for the request.
    instruments: &'a I,
    /// Selected branch evaluation and projection policies.
    owner: &'a A,
    /// Store and scratch borrowed from the running worker.
    frame: FrameLoan<'a, S>,
    /// Open file and its dictionary.
    resources: &'a mut R,
}
impl<'a, I: Instruments, A, S: Tables, R> PrefixUnionWriterService<'a, I, A, S, R> {
    /// Bind the caller's store without taking any retained allocations.
    pub(super) const fn new(
        instruments: &'a I,
        owner: &'a A,
        frame: FrameLoan<'a, S>,
        resources: &'a mut R,
    ) -> Self {
        Self {
            instruments,
            owner,
            frame,
            resources,
        }
    }
    /// Select the active branch only if both its file epoch and program agree.
    fn pending_branch<'program>(
        &self,
        prefix: &'program SyntaxPrefixProgram,
        branch: &UnionBranch,
    ) -> Option<PendingBranch<'program>> {
        let file = self.frame.0.scratch.prefix.as_deref()?;
        let entry = *file
            .states
            .get(usize::try_from(branch.matcher.0).unwrap_or(usize::MAX))?;
        if entry.epoch != file.file_epoch || file.evaluated_fingerprint != prefix.fingerprint {
            return None;
        }
        Some(PendingBranch {
            pending: PendingMatcher {
                program: prefix,
                matcher_id: branch.matcher,
            },
            initial: entry,
        })
    }
}
impl<I: Instruments, P, U: PrefixMaterializeServicePort, S: Tables, R: FileResourcesServicePort>
    PrefixUnionWriterService<'_, I, PrefixUnionService<I, P, U>, S, R>
{
    /// Resolve branches in order, stopping as soon as a branch requires fallback.
    fn resolve_branches(
        &mut self,
        ctx: &UnionMaterialize<'_>,
        inputs: &HitColumns<'_>,
    ) -> Result<PrefixResolution<ResolvedUnion>, OperatorFault> {
        let prefix = &ctx.program.as_ref().prefix;
        let branches = ctx.branches.iter().map(|branch| {
            let Some(PendingBranch { pending, initial }) = self.pending_branch(prefix, branch)
            else {
                return Ok(PrefixResolution::Fallback);
            };
            let PrefixResolution::Ready(state) = U::Writer::from((
                &self.owner.tables,
                FrameLoan::from(&mut *self.frame.0),
                &mut *self.resources,
            ))
            .resolve_pending_state(pending, ctx.extent, initial, inputs)?
            else {
                return Ok(PrefixResolution::Fallback);
            };
            Ok(PrefixResolution::Ready(ResolvedBranch {
                state,
                dedup: branch.dedup,
            }))
        });
        resolve_union_branches(ctx.extent, branches)
    }
}
impl<I: Instruments, P, U: PrefixMaterializeServicePort, S: Tables, R: FileResourcesServicePort>
    PrefixUnionWriterServicePort<S>
    for PrefixUnionWriterService<'_, I, PrefixUnionService<I, P, U>, S, R>
{
    /// Resolve and materialize a [`MatcherPlan::Union`] node across all branches with full fault parity.
    fn materialize_union(
        &mut self,
        ctx: &UnionMaterialize<'_>,
        inputs: &HitColumns<'_>,
    ) -> Result<PrefixResolution<NodeTable<S::Table>>, OperatorFault> {
        let PrefixResolution::Ready(resolved) = self.resolve_branches(ctx, inputs)? else {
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
                let slot = if skip_dedup == Presence::Present {
                    WriterSlot::Output(ctx.node)
                } else {
                    WriterSlot::Source
                };
                let frame = &mut *self.frame.0;
                let mut out = <S as WriterStoreServicePort>::Session::from((
                    &mut frame.store,
                    &mut frame.scratch,
                ))
                .temporary_writer(slot, &bound.shape, 0_usize.into())?;
                let mut fields: Vec<_> =
                    std::iter::repeat_with(|| TableFillServicePort::take(&mut out))
                        .take(bound.shape.as_ref().len())
                        .collect();
                let mut count = 0_usize;
                // Lend the writer the frame while iterating its saved positions.
                let hits =
                    std::mem::take(&mut frame.scratch.prefix.get_or_insert_default().hit_positions);
                let written = (|| -> Result<(), OperatorFault> {
                    let mut writer = U::Writer::from((
                        &self.owner.tables,
                        FrameLoan::from(&mut *frame),
                        &mut *self.resources,
                    ));
                    let rows = branch_hits(ctx, &bound.shape, &resolved, &hits, inputs);
                    for BranchHits { spec, tuples } in rows {
                        let stride = usize::from(spec.stride);
                        for tuple in tuples.chunks_exact(stride) {
                            writer.validate_hit(&spec, tuple, inputs)?;
                            if fields.is_empty() {
                                out.row(&[]);
                            } else {
                                for (field, &col) in fields.iter_mut().zip(spec.output) {
                                    field.push(writer.project_hit(&spec, col, tuple, inputs)?);
                                }
                            }
                            count += 1;
                        }
                    }
                    Ok(())
                })();
                frame.scratch.prefix.get_or_insert_default().hit_positions = hits;
                for mut field in fields {
                    if written.is_err() {
                        field.clear();
                    }
                    TableFillServicePort::column(&mut out, field);
                }
                let raw_table = out.finish();

                if let Err(fault) = written {
                    frame.store.release(raw_table);
                    return Err(fault);
                }
                if count == 0 {
                    frame.store.release(raw_table);
                    return Ok(PrefixResolution::Ready(NodeTable::Empty));
                }
                if skip_dedup == Presence::Present || count == 1 {
                    return Ok(PrefixResolution::Ready(NodeTable::Materialized(raw_table)));
                }
                let dedup_spec = union_write_spec(ctx, &bound.shape);
                U::Writer::from((
                    &self.owner.tables,
                    FrameLoan::from(&mut *frame),
                    &mut *self.resources,
                ))
                .deduplicate_table(&dedup_spec, raw_table, count.into())
                .map(PrefixResolution::Ready)
            },
        )
    }
}
/// The supplied resolver owns the active relation set, including any per-pass cache.
impl<F: FnMut(RelationInput) -> NativeExtent> PrefixExtentServicePort for F {
    fn resolve_matcher_extent(
        &mut self,
        prefix: &SyntaxPrefixProgram,
        matcher: &PrefixMatcher,
    ) -> PrefixResolution<NativeExtent> {
        let mut pair_extent = |source: &PrefixMatcher| {
            let extent = self(source.relation);
            let edges = source.edges_relation.map(&mut *self);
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

/// Consume branch results lazily, stopping before a later fault when an earlier branch falls back.
fn resolve_union_branches(
    extent: NativeExtent,
    branches: impl ExactSizeIterator<Item = Result<PrefixResolution<ResolvedBranch>, OperatorFault>>,
) -> Result<PrefixResolution<ResolvedUnion>, OperatorFault> {
    let mut states = Vec::with_capacity(branches.len());
    let mut non_empty_count = 0_usize;
    let mut single_dedup = PrefixDedup::Distinct;
    for branch in branches {
        let PrefixResolution::Ready(ResolvedBranch { state, dedup }) = branch? else {
            return Ok(PrefixResolution::Fallback);
        };
        match (state.status, extent) {
            (MatcherEvalStatus::EmptyOwn, NativeExtent::Own)
            | (MatcherEvalStatus::EmptyWhole, NativeExtent::Whole) => {}
            (MatcherEvalStatus::HitsOwn | MatcherEvalStatus::AllKindsOwn, NativeExtent::Own)
            | (
                MatcherEvalStatus::HitsWhole | MatcherEvalStatus::AllKindsWhole,
                NativeExtent::Whole,
            ) => {
                non_empty_count += 1;
                single_dedup = dedup;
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

/// Borrow or collect one branch's positions at a time, skipping unbound or zero-width tuples.
fn branch_hits<'a>(
    ctx: &'a UnionMaterialize<'a>,
    shape: &'a Shape,
    resolved: &'a ResolvedUnion,
    positions: &'a [Position],
    inputs: &'a HitColumns<'a>,
) -> impl Iterator<Item = BranchHits<'a>> {
    let prefix = &ctx.program.as_ref().prefix;
    ctx.branches
        .iter()
        .zip(&resolved.states)
        .filter_map(move |(branch, &state)| {
            let matcher = prefix
                .matchers
                .get(usize::try_from(branch.matcher.0).unwrap_or(usize::MAX))?;
            let spec = branch_write_spec(ctx, shape, branch, matcher);
            if usize::from(spec.stride) == 0 {
                return None;
            }
            Some(BranchHits {
                spec,
                tuples: branch_positions(matcher, state, ctx.extent, positions, inputs),
            })
        })
}

/// The projected union rows share the first branch's layout for distinct selection.
fn union_write_spec<'a>(ctx: &'a UnionMaterialize<'a>, shape: &'a Shape) -> WriteSpec<'a> {
    WriteSpec {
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
    }
}
