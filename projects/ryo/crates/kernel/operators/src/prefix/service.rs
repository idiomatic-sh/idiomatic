//! Public and internal orchestration entry points for fused single-pass syntax prefix execution.
use super::constants::{SOFT_CAP_PREFIX_ACTIVE, SOFT_CAP_PREFIX_HITS};
use super::interface::{PrefixScratchServicePort, PrefixSelectionServicePort, PrefixServicePort};
use super::types::PositionStack;
use super::types::{
    MatcherEvalStatus, PrefixEpoch, PrefixKindDispatch, PrefixScratch, PrefixSuspendDepth,
    SpanEpochs,
};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::types::PrefixResolution;
use crate::prefix_file::interface::PrefixFileServicePort;
use crate::prefix_pass::interface::PrefixPassServicePort;
use crate::prepare::concepts::prefix::types::{
    MatcherPlan, PrefixFingerprint, PrefixMatcherId, PrefixMaterializeMode, SyntaxPrefixProgram,
};
use crate::prepare::types::{Gate, PreparedProgram, Producer};
use crate::run::concepts::prefix_eval::interface::ActivePassServicePort as _;
use crate::run::concepts::prefix_eval::interface::PrefixEvalServicePort;
use crate::run::concepts::prefix_materialize::interface::{
    PrefixMaterializeServicePort, PrefixWriterServicePort as _,
};
use crate::run::concepts::prefix_materialize::types::{HitColumns, MatchSource};
use crate::run::concepts::prefix_pattern_eval::interface::{
    PatternFileServicePort as _, PrefixPatternEvalServicePort,
};
use crate::run::concepts::prefix_pattern_eval::types::{AnchorBudget, PatternState};
use crate::run::concepts::prefix_union::interface::{
    PrefixExtentServicePort as _, PrefixUnionServicePort, PrefixUnionWriterServicePort as _,
};
use crate::run::concepts::prefix_union::types::UnionMaterialize;
use crate::run::types::FileBuffers;
use crate::run::types::{
    NativeExtent, NodeTable, PrefixPassInput, RunPhase, TraversalFieldWords, WorkerStorage,
};
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use crate::steps::types::RelationInput;
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Presence;

// The first selection must be distinguishable from every unseen matcher,
// even when a pass creates scratch before any roots have been activated.
impl Default for PrefixScratch {
    fn default() -> Self {
        Self {
            file_epoch: PrefixEpoch::default(),
            evaluated_fingerprint: PrefixFingerprint::default(),
            // Zero is the unseen mark, including before the first explicit selection.
            active_epoch: PrefixEpoch(1),
            suspended_depth: PrefixSuspendDepth::default(),
            states: Vec::default(),
            active_marks: Vec::default(),
            active_list: Vec::default(),
            hit_positions: Vec::default(),
            multi_hits: Vec::default(),
            kind_active: Vec::default(),
            pattern_active: Vec::default(),
            union_active: Vec::default(),
            span_epochs: SpanEpochs::default(),
            desc_stack: PositionStack::default(),
            dispatch_cache: PrefixKindDispatch::default(),
            root_cache_fp: PrefixFingerprint::default(),
            root_matchers: FxHashMap::default(),
            walk_stack: Vec::default(),
            walk_visited: FxHashSet::default(),
        }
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

impl<I: Instruments, A, P, U, B> ObservationServicePort for PrefixService<I, A, P, U, B> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}

impl<
    I: Instruments,
    A: PrefixEvalServicePort + Clone + Send + Sync,
    P: PrefixPatternEvalServicePort + Clone + Send + Sync,
    U: PrefixMaterializeServicePort + Clone + Send + Sync,
    B: PrefixUnionServicePort + Clone + Send + Sync,
> PrefixServicePort for PrefixService<I, A, P, U, B>
{
    type Scratch = PrefixScratch;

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

    type Selection<'a, T: 'a, Prepared: 'a, F>
        = PrefixSelectionService<'a, I, Self, T, Prepared, F>
    where
        Self: 'a,
        F: FnMut(RelationInput) -> NativeExtent + 'a;
    type File<'a, S, D, R>
        = PrefixFileService<'a, I, Self, S, D, R>
    where
        Self: 'a,
        S: Tables + 'a,
        D: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}

/// The active roots and the scan share one worker loan until the pass finishes.
pub(super) struct PrefixSelectionService<'a, I, W, T, P, F> {
    /// Recorder supplied by the worker.
    instruments: &'a I,
    /// Worker retaining the scanner selected at construction.
    owner: &'a W,
    /// Lazy matcher state in the worker frame.
    buffers: &'a mut WorkerStorage<T, P>,
    /// Relation visibility for the lifetime of this selection.
    resolve: F,
}
impl<'a, I: Instruments, W, T, P, F> PrefixSelectionService<'a, I, W, T, P, F> {
    /// Lend the worker's observer, evaluator and exclusive buffers together.
    pub(super) const fn new(
        instruments: &'a I,
        owner: &'a W,
        buffers: &'a mut WorkerStorage<T, P>,
        resolve: F,
    ) -> Self {
        Self {
            instruments,
            owner,
            buffers,
            resolve,
        }
    }
}
impl<'a, I: Instruments, W: ObservationServicePort<Kit = I>, T, Prepared, F>
    From<(&'a W, &'a mut WorkerStorage<T, Prepared>, F)>
    for PrefixSelectionService<'a, I, W, T, Prepared, F>
where
    Self: PrefixPassServicePort,
{
    fn from((owner, buffers, resolve): (&'a W, &'a mut WorkerStorage<T, Prepared>, F)) -> Self {
        let mut selection = Self::new(owner.operation_observer(), owner, buffers, resolve);
        // Clear the old matcher IDs even when the caller supplies no roots.
        // Keep the program cache and any results until the next pass runs.
        selection.begin_active_selection();
        selection
    }
}
impl<I: Instruments, W, T, Prepared, F> PrefixSelectionServicePort
    for PrefixSelectionService<'_, I, W, T, Prepared, F>
{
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
        let scratch = self.buffers.prefix.get_or_insert_default().as_mut();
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
        let discovered = self.instruments.measure(
            concat!(module_path!(), stringify!(::discover_root_matchers)).into(),
            || {
                discover_root_matchers(
                    program,
                    root,
                    &mut scratch.walk_stack,
                    &mut scratch.walk_visited,
                )
            },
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
        let instruments = self.instruments;
        instruments.measure(
            concat!(module_path!(), stringify!(::activate_nodes)).into(),
            || {
                // An explicit list replaces any roots already added on this loan.
                if self
                    .buffers
                    .prefix
                    .as_deref()
                    .is_some_and(|state| !state.active_list.is_empty())
                {
                    self.begin_active_selection();
                }
                let prefix = &program.as_ref().prefix;
                if prefix.matchers.is_empty() {
                    return;
                }
                let scratch = self.buffers.prefix.get_or_insert_default().as_mut();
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
            },
        );
    }
}
impl<
    I: Instruments,
    A: PrefixEvalServicePort,
    P,
    U,
    B,
    T,
    Prepared,
    F: FnMut(RelationInput) -> NativeExtent,
> PrefixPassServicePort
    for PrefixSelectionService<'_, I, PrefixService<I, A, P, U, B>, T, Prepared, F>
{
    fn execute_active_pass(self, program: &PreparedProgram, input: &PrefixPassInput<'_>) {
        // Even a matcher-free pass must retire an existing file epoch. A
        // worker that has never scanned a prefix can still skip allocation.
        if program.as_ref().prefix.matchers.is_empty() && self.buffers.prefix.is_none() {
            return;
        }
        self.instruments.measure(
            concat!(module_path!(), stringify!(::execute_active_pass)).into(),
            || {
                A::Active::from((
                    &self.owner.scan,
                    self.buffers.prefix.get_or_insert_default().as_mut(),
                    self.resolve,
                ))
                .run_active_pass(&program.as_ref().prefix, input);
            },
        );
    }
}
/// A file loan retaining the policy, table store and the dictionary supplying its words.
pub(super) struct PrefixFileService<'a, I, W, S: Tables, D, R> {
    /// The same observer as the worker that opened this loan.
    instruments: &'a I,
    /// Components selected for this worker.
    owner: &'a W,
    /// Frame containing the prefix state and output store.
    buffers: FrameLoan<&'a mut FileBuffers<S>>,
    /// Relation visibility and grammar selected for this file.
    inputs: &'a D,
    /// File source bytes and dictionary.
    resources: &'a mut R,
}
impl<'a, I: Instruments, W, S: Tables, D, R> PrefixFileService<'a, I, W, S, D, R> {
    /// Bind the store, visibility and source to the worker before the first probe.
    pub(super) const fn new(
        instruments: &'a I,
        owner: &'a W,
        buffers: FrameLoan<&'a mut FileBuffers<S>>,
        inputs: &'a D,
        resources: &'a mut R,
    ) -> Self {
        Self {
            instruments,
            owner,
            buffers,
            inputs,
            resources,
        }
    }
    /// Resolve `node`'s active per-file [`PrefixMatcherId`] when prefix evaluation is live and unsuspended.
    fn active_node_matcher(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
    ) -> Option<PrefixMatcherId> {
        let scratch = self.buffers.0.scratch.prefix.as_deref()?;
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
}
impl<'a, I: Instruments, W: ObservationServicePort<Kit = I>, S: Tables, D, R>
    From<(&'a W, FrameLoan<&'a mut FileBuffers<S>>, &'a D, &'a mut R)>
    for PrefixFileService<'a, I, W, S, D, R>
{
    fn from(
        (owner, buffers, inputs, resources): (
            &'a W,
            FrameLoan<&'a mut FileBuffers<S>>,
            &'a D,
            &'a mut R,
        ),
    ) -> Self {
        Self::new(
            owner.operation_observer(),
            owner,
            buffers,
            inputs,
            resources,
        )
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
> PrefixFileServicePort for PrefixFileService<'_, I, PrefixService<I, A, P, U, B>, S, D, R>
{
    type Table = S::Table;
    /// A speculative fault leaves the matcher pending for demand.
    fn probe_active_matcher(&mut self, program: &PreparedProgram, node: PlanNodeId) -> Presence {
        let Some(mid) = self.active_node_matcher(program, node) else {
            return Presence::Absent;
        };
        let buffers = &mut self.buffers.0.scratch;
        let inputs = self.inputs;
        let resources = &mut *self.resources;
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
            .prefix
            .as_deref()
            .and_then(|scratch| scratch.states.get(idx))
            .map_or(MatcherEvalStatus::Unevaluated, |state| state.status);
        match (status, extent) {
            (MatcherEvalStatus::EmptyOwn, NativeExtent::Own)
            | (MatcherEvalStatus::EmptyWhole, NativeExtent::Whole) => Presence::Present,
            (MatcherEvalStatus::PendingOwn, NativeExtent::Own)
            | (MatcherEvalStatus::PendingWhole, NativeExtent::Whole) => {
                let field_words = match inputs.field_words() {
                    TraversalFieldWords::Fixed(words) | TraversalFieldWords::File(words) => words,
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
                        &mut PatternState::from(buffers.prefix.get_or_insert_default().as_mut()),
                    ),
                    MatcherPlan::TreePattern(_) | MatcherPlan::SingleNode { .. } => P::File::from(
                        (
                            &self.owner.patterns,
                            &mut PatternState::from(
                                buffers.prefix.get_or_insert_default().as_mut(),
                            ),
                        ),
                    )
                    .eval_pending_matcher(prefix, mid, &pass_in, AnchorBudget::AtMost(budget)),
                };
                // A speculative probe cannot prove emptiness on a fault. The matcher
                // remains pending so a demanded materialization reports the fault.
                if result.is_err() {
                    return Presence::Absent;
                }
                let after = buffers
                    .prefix
                    .as_deref()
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
    fn materialize_active_matcher(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
    ) -> Result<PrefixResolution<NodeTable<S::Table>>, OperatorFault> {
        let buffers = &mut *self.buffers.0;
        let inputs = self.inputs;
        let resources = &mut *self.resources;
        let RunPhase::File(file) = inputs.phase() else {
            return Ok(PrefixResolution::Fallback);
        };
        if buffers
            .scratch
            .prefix
            .as_deref()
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
        let kit = self.instruments;

        let point = super::constants::TRY_MATERIALIZE.into();
        let start = kit.enter(point);
        let answer = (|| {
            let mid = usize::try_from(binding.matcher.0).unwrap_or(usize::MAX);
            let Some(matcher) = prefix.matchers.get(mid) else {
                return Ok(PrefixResolution::Fallback);
            };
            let Some(scratch) = buffers.scratch.prefix.as_deref() else {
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
            let PrefixResolution::Ready(extent) = B::Extents::from(|rel| inputs.native_extent(rel))
                .resolve_matcher_extent(prefix, matcher)
            else {
                return Ok(PrefixResolution::Fallback);
            };
            let columns = HitColumns {
                tree: inputs.tree(),
                kind_words: inputs.kind_words(),
                text_kinds: inputs.text_kinds(),
                field_words: match inputs.field_words() {
                    TraversalFieldWords::Fixed(words) | TraversalFieldWords::File(words) => words,
                },
            };
            let frame = FrameLoan(&mut *buffers);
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
                return B::Writer::from((&self.owner.unions, frame, resources))
                    .materialize_union(&ctx, &columns);
            }
            let source = MatchSource {
                file,
                extent,
                columns,
                initial: entry,
            };
            U::Writer::from((&self.owner.tables, frame, resources))
                .materialize_prefix(program, node, source)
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

impl<T> From<PrefixResolution<T>> for Option<T> {
    fn from(value: PrefixResolution<T>) -> Self {
        match value {
            PrefixResolution::Ready(answer) => Some(answer),
            PrefixResolution::Fallback => None,
        }
    }
}

impl PrefixScratchServicePort for PrefixScratch {
    /// Advance the file epoch in constant time except on 32-bit wraparound.
    fn bump_file_epoch(&mut self) -> PrefixEpoch {
        let next = self.file_epoch.0.wrapping_add(1);
        if next == 0 {
            for state in &mut self.states {
                state.epoch = PrefixEpoch(0);
            }
            let spans = &mut self.span_epochs;
            for slice in [
                &mut spans.spans_valid_own,
                &mut spans.spans_invalid_own,
                &mut spans.spans_valid_whole,
                &mut spans.spans_invalid_whole,
            ] {
                slice.fill(PrefixEpoch(0));
            }
            spans.all_spans_valid_own = PrefixEpoch(0);
            spans.all_spans_invalid_own = PrefixEpoch(0);
            spans.all_spans_valid_whole = PrefixEpoch(0);
            spans.all_spans_invalid_whole = PrefixEpoch(0);
            self.file_epoch = PrefixEpoch(1);
        } else {
            self.file_epoch = PrefixEpoch(next);
        }
        self.file_epoch
    }

    /// Clear per-file prefix state in O(1) without releasing cross-file caches.
    fn clear_file(&mut self) {
        let _epoch = self.bump_file_epoch();
        self.hit_positions.clear();
        self.multi_hits.clear();
        self.active_list.clear();
        self.kind_active.clear();
        self.pattern_active.clear();
        self.union_active.clear();
        self.desc_stack.0.clear();
    }

    /// Clear per-file prefix state and shrink scratch arenas back to soft caps at file end.
    fn end_file_and_shrink(&mut self) {
        self.clear_file();
        if self.hit_positions.capacity() > SOFT_CAP_PREFIX_HITS {
            self.hit_positions.shrink_to(SOFT_CAP_PREFIX_HITS);
        }
        if self.multi_hits.capacity() > SOFT_CAP_PREFIX_HITS {
            self.multi_hits.shrink_to(SOFT_CAP_PREFIX_HITS);
        }
        for vec in [
            &mut self.active_list,
            &mut self.kind_active,
            &mut self.pattern_active,
            &mut self.union_active,
        ] {
            if vec.capacity() > SOFT_CAP_PREFIX_ACTIVE {
                vec.shrink_to(SOFT_CAP_PREFIX_ACTIVE);
            }
        }
        if self.desc_stack.0.capacity() > SOFT_CAP_PREFIX_ACTIVE {
            self.desc_stack.0.shrink_to(SOFT_CAP_PREFIX_ACTIVE);
        }
    }

    /// Clear cross-file worker caches (`root_matchers`, `dispatch_cache`) at request end.
    fn clear_request(&mut self) {
        self.end_file_and_shrink();
        self.root_matchers.clear();
        self.root_cache_fp = PrefixFingerprint(0);
        self.dispatch_cache = PrefixKindDispatch::default();
    }
}
