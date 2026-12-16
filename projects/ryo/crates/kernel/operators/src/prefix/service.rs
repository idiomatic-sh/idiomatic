//! Public and internal orchestration entry points for fused single-pass syntax prefix execution.
use super::constants::{SOFT_CAP_PREFIX_ACTIVE, SOFT_CAP_PREFIX_HITS};
use super::interface::{PrefixSelectionServicePort, PrefixServicePort, PrefixStorageServicePort};
use super::types::{MatcherEvalStatus, PrefixEpoch, PrefixKindDispatch, PrefixScratch};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::types::PrefixResolution;
use crate::prefix_file::interface::PrefixFileServicePort;
use crate::prefix_pass::interface::PrefixPassServicePort;
use crate::prepare::concepts::prefix::types::{
    MatcherPlan, PrefixFingerprint, PrefixMatcherId, PrefixMaterializeMode, SyntaxPrefixProgram,
};
use crate::prepare::types::{Gate, PreparedProgram, Producer};
use crate::run::concepts::prefix_eval;
use crate::run::concepts::prefix_eval::interface::ActivePassServicePort as _;
use crate::run::concepts::prefix_eval::interface::PrefixEvalServicePort;
use crate::run::concepts::prefix_materialize::interface::{
    PrefixMaterializeServicePort, PrefixWriterServicePort as _,
};
use crate::run::concepts::prefix_materialize::types::{HitColumns, MatchSource};
use crate::run::concepts::prefix_pattern_eval::interface::PrefixPatternEvalServicePort;
use crate::run::concepts::prefix_pattern_eval::types::{AnchorBudget, PatternState};
use crate::run::concepts::prefix_union::interface::{
    PrefixExtentServicePort as _, PrefixUnionServicePort, PrefixUnionWriterServicePort as _,
};
use crate::run::concepts::prefix_union::types::UnionMaterialize;
use crate::run::types::{
    FieldWords, FileBuffers, NativeExtent, NodeTable, PrefixPassInput, RunPhase, WorkerStorage,
};
use crate::steps::types::NodeAddress;
use crate::steps::types::PlanNodeId;
use crate::steps::types::RelationInput;
use instrumentation::Instruments;
use rustc_hash::FxHashSet;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Presence;

impl<T, P> PrefixStorageServicePort for WorkerStorage<T, P> {
    /// Returns a shared reference to the syntax prefix scratch if it has been initialized.
    #[inline]
    fn prefix_ref(&self) -> Option<&PrefixScratch> {
        self.prefix.as_deref()
    }

    /// Returns a mutable reference to the syntax prefix scratch, allocating lazily on first use.
    #[inline]
    fn prefix_mut(&mut self) -> &mut PrefixScratch {
        self.prefix.get_or_insert_with(|| {
            let mut scratch = Box::<PrefixScratch>::default();
            scratch.active_epoch = PrefixEpoch(1);
            scratch
        })
    }
    /// Clear per-file prefix state in O(1) without releasing cross-file caches.
    fn clear_prefix_file(&mut self) {
        let Some(scratch) = self.prefix.as_deref_mut() else {
            return;
        };
        let _epoch = prefix_eval::service::bump_file_epoch(scratch);
        scratch.hit_positions.clear();
        scratch.multi_hits.clear();
        scratch.active_list.clear();
        scratch.kind_active.clear();
        scratch.pattern_active.clear();
        scratch.union_active.clear();
        scratch.desc_stack.clear();
    }

    /// Clear per-file prefix state and shrink scratch arenas back to soft caps at file end.
    fn end_prefix_file(&mut self) {
        self.clear_prefix_file();
        let Some(scratch) = self.prefix.as_deref_mut() else {
            return;
        };
        if scratch.hit_positions.capacity() > SOFT_CAP_PREFIX_HITS {
            scratch.hit_positions.shrink_to(SOFT_CAP_PREFIX_HITS);
        }
        if scratch.multi_hits.capacity() > SOFT_CAP_PREFIX_HITS {
            scratch.multi_hits.shrink_to(SOFT_CAP_PREFIX_HITS);
        }
        if scratch.active_list.capacity() > SOFT_CAP_PREFIX_ACTIVE {
            scratch.active_list.shrink_to(SOFT_CAP_PREFIX_ACTIVE);
        }
        if scratch.kind_active.capacity() > SOFT_CAP_PREFIX_ACTIVE {
            scratch.kind_active.shrink_to(SOFT_CAP_PREFIX_ACTIVE);
        }
        if scratch.pattern_active.capacity() > SOFT_CAP_PREFIX_ACTIVE {
            scratch.pattern_active.shrink_to(SOFT_CAP_PREFIX_ACTIVE);
        }
        if scratch.union_active.capacity() > SOFT_CAP_PREFIX_ACTIVE {
            scratch.union_active.shrink_to(SOFT_CAP_PREFIX_ACTIVE);
        }
        if scratch.desc_stack.capacity() > SOFT_CAP_PREFIX_ACTIVE {
            scratch.desc_stack.shrink_to(SOFT_CAP_PREFIX_ACTIVE);
        }
    }

    /// Clear cross-file worker caches (`root_matchers`, `dispatch_cache`) at request end.
    fn clear_prefix_request(&mut self) {
        self.end_prefix_file();
        let Some(scratch) = self.prefix.as_deref_mut() else {
            return;
        };
        scratch.root_matchers.clear();
        scratch.root_cache_fp = PrefixFingerprint(0);
        scratch.dispatch_cache = PrefixKindDispatch::default();
    }
}

/// Mark one [`PrefixMatcherId`] active in disjoint active-set fields for the current file.
#[inline]
fn mark_matcher_active_fields(
    active_marks: &mut Vec<PrefixEpoch>,
    active_list: &mut Vec<PrefixMatcherId>,
    active_epoch: PrefixEpoch,
    mid: PrefixMatcherId,
) {
    let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
    if active_marks.len() <= idx {
        active_marks.resize(idx + 1, PrefixEpoch(0));
    }
    if let Some(mark) = active_marks.get_mut(idx)
        && *mark != active_epoch
    {
        *mark = active_epoch;
        active_list.push(mid);
    }
}

/// Collect `mid` and any nested `TreePattern` seed or `Union` branch matchers into `found`.
fn collect_matcher_deps(
    prefix: &SyntaxPrefixProgram,
    mid: PrefixMatcherId,
    found: &mut Vec<PrefixMatcherId>,
) {
    if !found.contains(&mid) {
        found.push(mid);
    }
    let Some(matcher) = prefix
        .matchers
        .get(usize::try_from(mid.0).unwrap_or(usize::MAX))
    else {
        return;
    };
    match &matcher.plan {
        MatcherPlan::SingleNode { .. } => {}
        MatcherPlan::TreePattern(pattern) => {
            for node in &pattern.nodes {
                if let Some(seed_mid) = node.seed
                    && !found.contains(&seed_mid)
                {
                    found.push(seed_mid);
                }
            }
        }
        MatcherPlan::Union(branches) => {
            for branch in branches {
                collect_matcher_deps(prefix, branch.matcher, found);
            }
        }
    }
}

/// Walk strictly along `Gate`-required producers from `root` to collect maximal frontier matchers.
fn discover_root_matchers(
    program: &PreparedProgram,
    root: PlanNodeId,
    stack: &mut Vec<PlanNodeId>,
    visited: &mut FxHashSet<PlanNodeId>,
) -> Box<[PrefixMatcherId]> {
    let prefix = &program.as_ref().prefix;
    stack.clear();
    visited.clear();
    stack.push(root);
    let mut found: Vec<PrefixMatcherId> = Vec::new();
    while let Some(node_id) = stack.pop() {
        if !visited.insert(node_id) {
            continue;
        }
        let idx = NodeAddress::from(node_id).0;
        if let Some(mid) = prefix.node_to_matcher.get(idx).copied().flatten() {
            collect_matcher_deps(prefix, mid, &mut found);
            continue;
        }
        let Some(bound) = program.as_ref().nodes.get(idx) else {
            continue;
        };
        match &bound.summary.gate {
            Gate::AllOf(inputs) | Gate::AnyOf(inputs) => {
                for &input in &inputs.0 {
                    if let Some(Producer::Node(prior)) = bound.producers.get(usize::from(input)) {
                        stack.push(*prior);
                    }
                }
            }
            Gate::Always => {}
        }
    }
    stack.clear();
    visited.clear();
    found.into_boxed_slice()
}

/// Fused syntax scan shared by the prepared groups in a worker.
#[derive(Clone)]
pub(super) struct PrefixService<I, A, P, U, B> {
    /// Worker recorder.
    instruments: I,
    /// Fused scan of active syntax matchers.
    scan: A,
    /// Evaluation of deferred patterns.
    patterns: P,
    /// Projection and deduplication of resolved hits.
    tables: U,
    /// Materialization of alternative matchers.
    unions: B,
    /// Candidate limit used for speculative stop checks.
    stop_anchor_limit: Count,
}
impl<I, A, P, U, B> PrefixService<I, A, P, U, B>
where
    I: Instruments,
{
    /// Install the recorder and collaborators before any file is scanned.
    pub(super) const fn new(
        instruments: I,
        scan: A,
        patterns: P,
        tables: U,
        unions: B,
        stop_anchor_limit: Count,
    ) -> Self {
        Self {
            instruments,
            scan,
            patterns,
            tables,
            unions,
            stop_anchor_limit,
        }
    }
}

/// Resolve `node`'s active per-file [`PrefixMatcherId`] when prefix evaluation is live and unsuspended.
fn active_node_matcher<T, P>(
    program: &PreparedProgram,
    node: PlanNodeId,
    buffers: &WorkerStorage<T, P>,
) -> Option<PrefixMatcherId> {
    let scratch = buffers.prefix_ref()?;
    let prefix = &program.as_ref().prefix;
    if scratch.suspended_depth.0 > 0 || scratch.evaluated_fingerprint != prefix.fingerprint {
        return None;
    }
    let mid = prefix
        .node_to_matcher
        .get(NodeAddress::from(node).0)
        .copied()??;
    let state = scratch
        .states
        .get(usize::try_from(mid.0).unwrap_or(usize::MAX))?;
    (state.epoch == scratch.file_epoch).then_some(mid)
}

impl<
    I: Instruments,
    A: PrefixEvalServicePort + Clone + Send + Sync,
    P: PrefixPatternEvalServicePort + Clone + Send + Sync,
    U: PrefixMaterializeServicePort + Clone + Send + Sync,
    B: PrefixUnionServicePort + Clone + Send + Sync,
> PrefixServicePort for PrefixService<I, A, P, U, B>
{
    /// Whether `program` contains at least one compiled kind-dispatched syntax prefix matcher.
    fn has_matchers(&self, program: &PreparedProgram) -> Presence {
        if program.as_ref().prefix.matchers.is_empty() {
            Presence::Absent
        } else {
            Presence::Present
        }
    }

    /// Number of deduplicated prefix matchers compiled into `program`.
    fn compiled_matcher_count(&self, program: &PreparedProgram) -> Count {
        Count::from(program.as_ref().prefix.matchers.len())
    }

    /// Number of `PlanNodeId`s bound to a syntax prefix matcher in `program`.
    fn compiled_node_count(&self, program: &PreparedProgram) -> Count {
        Count::from(
            program
                .as_ref()
                .prefix
                .node_to_matcher
                .iter()
                .filter(|entry| entry.is_some())
                .count(),
        )
    }

    type Selection<'a, T: 'a, Prepared: 'a>
        = PrefixSelectionService<'a, A, T, Prepared>
    where
        Self: 'a;
    type File<'a, S, D, R>
        = PrefixFile<'a, Self, S, D, R>
    where
        Self: 'a,
        S: Tables + 'a,
        D: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}

/// The scanner and matcher state belong to the same worker for an entire selection.
pub(super) struct PrefixSelectionService<'a, A, T, P> {
    /// Fused pass implementation installed by the composition root.
    scan: &'a A,
    /// Lazy matcher state in the worker frame.
    buffers: &'a mut WorkerStorage<T, P>,
}
impl<'a, I, A, B, C, D, T, P>
    From<(
        &'a PrefixService<I, A, B, C, D>,
        &'a mut WorkerStorage<T, P>,
    )> for PrefixSelectionService<'a, A, T, P>
{
    fn from(
        (owner, buffers): (
            &'a PrefixService<I, A, B, C, D>,
            &'a mut WorkerStorage<T, P>,
        ),
    ) -> Self {
        Self {
            scan: &owner.scan,
            buffers,
        }
    }
}
impl<A: PrefixEvalServicePort, T, P> PrefixSelectionServicePort
    for PrefixSelectionService<'_, A, T, P>
{
    type Pass<F>
        = PrefixPassService<Self, F>
    where
        F: FnMut(RelationInput) -> NativeExtent;
    /// Advance `active_epoch` and reset `active_list` in O(1) before collecting surviving rule roots.
    fn begin_active_selection(&mut self) {
        let Some(scratch) = self.buffers.prefix.as_deref_mut() else {
            return;
        };
        let next = scratch.active_epoch.0.wrapping_add(1);
        if next == 0 {
            scratch.active_marks.fill(PrefixEpoch(0));
            scratch.active_epoch = PrefixEpoch(1);
        } else {
            scratch.active_epoch = PrefixEpoch(next);
        }
        scratch.active_list.clear();
    }
    /// Activate all `Gate`-reachable frontier syntax prefix matchers for `root` (cached per worker).
    fn activate_root(&mut self, program: &PreparedProgram, root: PlanNodeId) {
        let prefix = &program.as_ref().prefix;
        if prefix.matchers.is_empty() {
            return;
        }
        let scratch = self.buffers.prefix_mut();
        if scratch.root_cache_fp != prefix.fingerprint {
            scratch.root_matchers.clear();
            scratch.root_cache_fp = prefix.fingerprint;
        }
        if let Some(cached) = scratch.root_matchers.get(&root) {
            for &mid in cached {
                mark_matcher_active_fields(
                    &mut scratch.active_marks,
                    &mut scratch.active_list,
                    scratch.active_epoch,
                    mid,
                );
            }
            return;
        }
        let discovered = discover_root_matchers(
            program,
            root,
            &mut scratch.walk_stack,
            &mut scratch.walk_visited,
        );
        for &mid in &discovered {
            mark_matcher_active_fields(
                &mut scratch.active_marks,
                &mut scratch.active_list,
                scratch.active_epoch,
                mid,
            );
        }
        let _old = scratch.root_matchers.insert(root, discovered);
    }
    fn activate_nodes(&mut self, program: &PreparedProgram, active_nodes: &[PlanNodeId]) {
        let prefix = &program.as_ref().prefix;
        if prefix.matchers.is_empty() {
            return;
        }
        self.begin_active_selection();
        let scratch = self.buffers.prefix_mut();
        for &node in active_nodes {
            if let Some(mid) = prefix
                .node_to_matcher
                .get(NodeAddress::from(node).0)
                .copied()
                .flatten()
            {
                mark_matcher_active_fields(
                    &mut scratch.active_marks,
                    &mut scratch.active_list,
                    scratch.active_epoch,
                    mid,
                );
            }
        }
    }
}
/// Consume the resolver exactly once with its selection.
pub(super) struct PrefixPassService<S, F> {
    /// Matcher state selected by the active worker.
    selection: S,
    /// Resolves which syntax extent each relation sees.
    resolve: F,
}
impl<S, F> From<(S, F)> for PrefixPassService<S, F> {
    fn from((selection, resolve): (S, F)) -> Self {
        Self { selection, resolve }
    }
}
impl<A: PrefixEvalServicePort, T, P, F: FnMut(RelationInput) -> NativeExtent> PrefixPassServicePort
    for PrefixPassService<PrefixSelectionService<'_, A, T, P>, F>
{
    fn execute_active_pass(self, program: &PreparedProgram, input: &PrefixPassInput<'_>) {
        if program.as_ref().prefix.matchers.is_empty() {
            return;
        }
        A::Active::from((
            self.selection.scan,
            self.selection.buffers.prefix_mut(),
            self.resolve,
        ))
        .run_active_pass(&program.as_ref().prefix, input);
    }
    fn run_prefix_pass(
        mut self,
        program: &PreparedProgram,
        active_nodes: &[PlanNodeId],
        input: &PrefixPassInput<'_>,
    ) {
        // The empty selection must expire any matches from the previous pass.
        self.selection.activate_nodes(program, active_nodes);
        self.execute_active_pass(program, input);
    }
}
/// A file loan retaining the policy, table store and the dictionary supplying its words.
pub(super) struct PrefixFile<'a, W, S: Tables, D, R> {
    /// Components selected for this worker.
    owner: &'a W,
    /// Frame containing the prefix state and output store.
    buffers: &'a mut FileBuffers<S>,
    /// Relation visibility and grammar selected for this file.
    inputs: &'a D,
    /// File source bytes and dictionary.
    resources: &'a mut R,
}

impl<'a, W, S: Tables, D, R> From<(&'a W, &'a mut FileBuffers<S>, &'a D, &'a mut R)>
    for PrefixFile<'a, W, S, D, R>
{
    fn from(
        (owner, buffers, inputs, resources): (&'a W, &'a mut FileBuffers<S>, &'a D, &'a mut R),
    ) -> Self {
        Self {
            owner,
            buffers,
            inputs,
            resources,
        }
    }
}

impl<
    I: Instruments,
    A,
    P: PrefixPatternEvalServicePort,
    U: PrefixMaterializeServicePort,
    B: PrefixUnionServicePort,
    S: Tables,
    D: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
> PrefixFileServicePort for PrefixFile<'_, PrefixService<I, A, P, U, B>, S, D, R>
{
    type Table = S::Table;
    /// A speculative fault leaves the matcher pending for demand.
    fn is_known_empty(&mut self, program: &PreparedProgram, node: PlanNodeId) -> Presence {
        let buffers = &mut self.buffers.scratch;
        let inputs = self.inputs;
        let resources = &mut *self.resources;
        let Some(mid) = active_node_matcher(program, node, buffers) else {
            return Presence::Absent;
        };
        let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
        let prefix = &program.as_ref().prefix;
        let Some(matcher) = prefix.matchers.get(idx) else {
            return Presence::Absent;
        };
        let PrefixResolution::Ready(extent) = B::Extents::from(|rel| inputs.native_extent(rel))
            .resolve_matcher_extent(prefix, matcher)
        else {
            return Presence::Absent;
        };
        let status = buffers
            .prefix_ref()
            .and_then(|scratch| scratch.states.get(idx))
            .map_or(MatcherEvalStatus::Unevaluated, |state| state.status);
        match (status, extent) {
            (MatcherEvalStatus::EmptyOwn, NativeExtent::Own)
            | (MatcherEvalStatus::EmptyWhole, NativeExtent::Whole) => Presence::Present,
            (MatcherEvalStatus::PendingOwn, NativeExtent::Own)
            | (MatcherEvalStatus::PendingWhole, NativeExtent::Whole) => {
                let field_words = match inputs.field_words() {
                    FieldWords::Fixed(words) | FieldWords::File(words) => words,
                };
                let pass_in = PrefixPassInput {
                    tree: inputs.tree(),
                    source: resources.source(),
                    kind_words: inputs.kind_words(),
                    field_words,
                    text_kinds: inputs.text_kinds(),
                };
                let budget = self.owner.stop_anchor_limit;

                let result = match &matcher.plan {
                    MatcherPlan::Union(_) => self.owner.unions.eval_pending_union(
                        prefix,
                        mid,
                        &pass_in,
                        budget,
                        &mut PatternState::from(buffers.prefix_mut()),
                    ),
                    MatcherPlan::TreePattern(_) | MatcherPlan::SingleNode { .. } => {
                        self.owner.patterns.eval_pending_matcher(
                            prefix,
                            mid,
                            &pass_in,
                            AnchorBudget::AtMost(budget),
                            &mut PatternState::from(buffers.prefix_mut()),
                        )
                    }
                };
                // A speculative probe cannot prove emptiness on a fault. The matcher
                // remains pending so a demanded materialization reports the fault.
                if result.is_err() {
                    return Presence::Absent;
                }
                let after = buffers
                    .prefix_ref()
                    .and_then(|scratch| scratch.states.get(idx))
                    .map_or(MatcherEvalStatus::Unevaluated, |state| state.status);
                if matches!(
                    (after, extent),
                    (MatcherEvalStatus::EmptyOwn, NativeExtent::Own)
                        | (MatcherEvalStatus::EmptyWhole, NativeExtent::Whole)
                ) {
                    Presence::Present
                } else {
                    Presence::Absent
                }
            }
            _ => Presence::Absent,
        }
    }

    /// Publish on first demand, preserving fallback separately from an absent table.
    fn try_materialize(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
    ) -> Result<PrefixResolution<NodeTable<S::Table>>, OperatorFault> {
        let buffers = &mut *self.buffers;
        let inputs = self.inputs;
        let resources = &mut *self.resources;
        let RunPhase::File(file) = inputs.phase() else {
            return Ok(PrefixResolution::Fallback);
        };
        if buffers
            .scratch
            .prefix_ref()
            .is_none_or(|scratch| scratch.suspended_depth.0 != 0)
        {
            return Ok(PrefixResolution::Fallback);
        }
        let prefix = &program.as_ref().prefix;
        let Some(binding) = prefix
            .node_to_binding
            .get(NodeAddress::from(node).0)
            .and_then(Option::as_ref)
        else {
            return Ok(PrefixResolution::Fallback);
        };
        let kit = &self.owner.instruments;

        let point = super::constants::TRY_MATERIALIZE.into();
        let start = kit.enter(point);
        let answer =
            (|| {
                let mid = usize::try_from(binding.matcher.0).unwrap_or(usize::MAX);
                let Some(matcher) = prefix.matchers.get(mid) else {
                    return Ok(PrefixResolution::Fallback);
                };
                let Some(scratch) = buffers.scratch.prefix_ref() else {
                    return Ok(PrefixResolution::Fallback);
                };
                let Some(&entry) = scratch.states.get(mid) else {
                    return Ok(PrefixResolution::Fallback);
                };
                if entry.epoch != scratch.file_epoch
                    || scratch.evaluated_fingerprint != prefix.fingerprint
                {
                    return Ok(PrefixResolution::Fallback);
                }
                let PrefixResolution::Ready(extent) =
                    B::Extents::from(|rel| inputs.native_extent(rel))
                        .resolve_matcher_extent(prefix, matcher)
                else {
                    return Ok(PrefixResolution::Fallback);
                };
                let columns = HitColumns {
                    tree: inputs.tree(),
                    kind_words: inputs.kind_words(),
                    text_kinds: inputs.text_kinds(),
                    field_words: match inputs.field_words() {
                        FieldWords::Fixed(words) | FieldWords::File(words) => words,
                    },
                };
                if let MatcherPlan::Union(branches) = &matcher.plan {
                    if matches!(
                        (entry.status, extent),
                        (MatcherEvalStatus::EmptyOwn, NativeExtent::Own)
                            | (MatcherEvalStatus::EmptyWhole, NativeExtent::Whole)
                    ) {
                        return Ok(PrefixResolution::Ready(NodeTable::Empty));
                    }
                    if entry.status == MatcherEvalStatus::Fallback
                        || binding.mode != PrefixMaterializeMode::Direct
                    {
                        return Ok(PrefixResolution::Fallback);
                    }
                    let ctx = UnionMaterialize {
                        program,
                        node,
                        branches,
                        extent,
                        file,
                    };
                    return B::Writer::from((&self.owner.unions, &mut buffers.store, resources))
                        .materialize_union(&ctx, &mut buffers.scratch, &columns);
                }
                let source = MatchSource {
                    file,
                    extent,
                    columns,
                    initial: entry,
                };
                U::Writer::from((&self.owner.tables, &mut buffers.store, resources))
                    .materialize_prefix(program, node, &mut buffers.scratch, source)
            })();
        let outcome = match &answer {
            Ok(PrefixResolution::Fallback) => stringify!(Fallback),
            Ok(PrefixResolution::Ready(NodeTable::Empty)) => stringify!(Empty),
            Ok(PrefixResolution::Ready(NodeTable::Materialized(_))) => stringify!(Materialized),
            Ok(PrefixResolution::Ready(NodeTable::Absent)) => stringify!(Absent),
            Err(_fault) => stringify!(Failed),
        };
        kit.outcome(point, outcome.into());
        kit.leave(start, &[]);
        answer
    }
}
