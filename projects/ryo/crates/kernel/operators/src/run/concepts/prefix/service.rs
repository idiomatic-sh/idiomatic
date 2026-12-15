//! Public and internal orchestration entry points for fused single-pass syntax prefix execution.

use super::constants::{SOFT_CAP_PREFIX_ACTIVE, SOFT_CAP_PREFIX_HITS};
use super::types::{MatcherEvalStatus, PrefixEpoch, PrefixKindDispatch, PrefixScratch};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::demands::service::plan_index;
use crate::prepare::concepts::prefix::types::{
    MatcherPlan, PrefixFingerprint, PrefixMatcherId, PrefixMaterializeMode,
};
use crate::prepare::types::{Gate, PreparedProgram, Producer};
use crate::run::concepts::prefix::interface::PrefixServicePort;
use crate::run::concepts::prefix_eval::{self, interface::PrefixEvalServicePort as _};
use crate::run::concepts::prefix_materialize::interface::PrefixMaterializeServicePort as _;
use crate::run::concepts::prefix_pattern_eval::interface::PrefixPatternEvalServicePort as _;
use crate::run::concepts::prefix_union::interface::PrefixUnionServicePort as _;
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::{prefix_match, prefix_materialize, prefix_pattern_eval, prefix_union};
use crate::run::interface::PlanInputs;
use crate::run::types::{FileBuffers, NativeExtent, NodeTable, PrefixPassInput, TableHandle};
use crate::steps::types::{PlanNodeId, RelationInput};
use ryo_table::{table::types::Count, worker_tables::interface::WorkerTablesServicePort as Tables};
use ryo_tree::tree_read::types::Presence;

impl<T, P> crate::run::types::WorkerStorage<T, P> {
    /// Returns a shared reference to the syntax prefix scratch if it has been initialized.
    #[inline]
    pub(crate) fn prefix_ref(&self) -> Option<&PrefixScratch> {
        self.prefix.as_deref()
    }

    /// Returns a mutable reference to the syntax prefix scratch, allocating lazily on first use.
    #[inline]
    pub(crate) fn prefix_mut(&mut self) -> &mut PrefixScratch {
        self.prefix.get_or_insert_with(|| {
            let mut scratch = Box::<PrefixScratch>::default();
            scratch.active_epoch = PrefixEpoch(1);
            scratch
        })
    }
}

/// Whether `program` contains at least one compiled kind-dispatched syntax prefix matcher.
#[must_use = "Check whether any prefix matchers exist before running a prefix pass."]
pub fn has_matchers(program: &PreparedProgram) -> Presence {
    if program.as_ref().prefix.matchers.is_empty() {
        Presence::Absent
    } else {
        Presence::Present
    }
}

/// Number of deduplicated prefix matchers compiled into `program`.
#[must_use = "Inspect compiled matcher count for diagnostics or verification."]
pub fn compiled_matcher_count(program: &PreparedProgram) -> Count {
    Count::from(program.as_ref().prefix.matchers.len())
}

/// Number of `PlanNodeId`s bound to a syntax prefix matcher in `program`.
#[must_use = "Inspect compiled prefix node count for diagnostics or verification."]
pub fn compiled_node_count(program: &PreparedProgram) -> Count {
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

/// Advance `active_epoch` and reset `active_list` in O(1) before collecting surviving rule roots.
pub fn begin_active_selection<S>(buffers: &mut FileBuffers<S>)
where
    S: Tables,
{
    let Some(scratch) = buffers.scratch.prefix.as_deref_mut() else {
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

/// Mark one [`PrefixMatcherId`] active in `scratch` for the current file.
#[inline]
fn mark_matcher_active(scratch: &mut PrefixScratch, mid: PrefixMatcherId) {
    mark_matcher_active_fields(
        &mut scratch.active_marks,
        &mut scratch.active_list,
        scratch.active_epoch,
        mid,
    );
}

/// Collect `mid` and any nested `TreePattern` seed or `Union` branch matchers into `found`.
fn collect_matcher_deps(
    prefix: &crate::prepare::concepts::prefix::types::SyntaxPrefixProgram,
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
    scratch: &mut PrefixScratch,
) -> Box<[PrefixMatcherId]> {
    let prefix = &program.as_ref().prefix;
    scratch.walk_stack.clear();
    scratch.walk_visited.clear();
    scratch.walk_stack.push(root);
    let mut found: Vec<PrefixMatcherId> = Vec::new();
    while let Some(node_id) = scratch.walk_stack.pop() {
        if !scratch.walk_visited.insert(node_id) {
            continue;
        }
        let idx = plan_index(node_id).0;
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
                        scratch.walk_stack.push(*prior);
                    }
                }
            }
            Gate::Always => {}
        }
    }
    scratch.walk_stack.clear();
    scratch.walk_visited.clear();
    found.into_boxed_slice()
}

/// Activate all `Gate`-reachable frontier syntax prefix matchers for `root` (cached per worker).
pub fn activate_root<S>(buffers: &mut FileBuffers<S>, program: &PreparedProgram, root: PlanNodeId)
where
    S: Tables,
{
    let prefix = &program.as_ref().prefix;
    if prefix.matchers.is_empty() {
        return;
    }
    let scratch = buffers.scratch.prefix_mut();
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
    let discovered = discover_root_matchers(program, root, scratch);
    for &mid in &discovered {
        mark_matcher_active(scratch, mid);
    }
    let _old = scratch.root_matchers.insert(root, discovered);
}

/// Fused syntax scan shared by the prepared groups in a worker.
#[derive(Clone, Debug)]
pub struct PrefixService<I, T> {
    /// Recorder selected by the worker's composition root.
    instruments: I,
    /// Selected syntax lookup.
    reader: T,
}

impl<I: instrumentation::Instruments, T: ryo_tree::tree_lookup::interface::TreeLookupServicePort>
    ObservationServicePort for PrefixService<I, T>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}

impl<I: instrumentation::Instruments, T: ryo_tree::tree_lookup::interface::TreeLookupServicePort>
    PrefixService<I, T>
{
    /// Install the worker recorder once for every active pass.
    #[must_use = "Keep the service for syntax scans."]
    pub const fn new(instruments: I, reader: T) -> Self {
        Self {
            instruments,
            reader,
        }
    }

    /// Run the single-pass syntax prefix scan for all matchers previously activated via [`activate_root`].
    pub fn execute_active_pass<S>(
        &self,
        program: &PreparedProgram,
        input: &PrefixPassInput<'_>,
        resolve_extent: impl FnMut(RelationInput) -> NativeExtent,
        buffers: &mut FileBuffers<S>,
    ) where
        S: Tables,
    {
        if program.as_ref().prefix.matchers.is_empty() {
            return;
        }
        let pass = prefix_match::factory::new(&self.instruments, &self.reader);
        let patterns = prefix_pattern_eval::factory::new(&pass);
        let scan = prefix_eval::factory::new(&pass, &patterns);
        scan.run_active_pass(
            &program.as_ref().prefix,
            input,
            resolve_extent,
            buffers.scratch.prefix_mut(),
        );
    }

    /// Run the single-pass syntax prefix scan for an explicit slice of active `PlanNodeId`s.
    pub fn run_prefix_pass<S>(
        &self,
        program: &PreparedProgram,
        active_nodes: &[PlanNodeId],
        input: &PrefixPassInput<'_>,
        resolve_extent: impl FnMut(RelationInput) -> NativeExtent,
        buffers: &mut FileBuffers<S>,
    ) where
        S: Tables,
    {
        let prefix = &program.as_ref().prefix;
        if prefix.matchers.is_empty() || active_nodes.is_empty() {
            return;
        }
        begin_active_selection(buffers);
        let scratch = buffers.scratch.prefix_mut();
        for &node in active_nodes {
            if let Some(mid) = prefix
                .node_to_matcher
                .get(plan_index(node).0)
                .copied()
                .flatten()
            {
                mark_matcher_active(scratch, mid);
            }
        }
        self.execute_active_pass(program, input, resolve_extent, buffers);
    }
}

/// Resolve `node`'s active per-file [`PrefixMatcherId`] when prefix evaluation is live and unsuspended.
fn active_node_matcher<S>(
    program: &PreparedProgram,
    node: PlanNodeId,
    buffers: &FileBuffers<S>,
) -> Option<PrefixMatcherId>
where
    S: Tables,
{
    let scratch = buffers.scratch.prefix_ref()?;
    let prefix = &program.as_ref().prefix;
    if scratch.suspended_depth.0 > 0 || scratch.evaluated_fingerprint != prefix.fingerprint {
        return None;
    }
    let mid = prefix.node_to_matcher.get(plan_index(node).0).copied()??;
    let state = scratch
        .states
        .get(usize::try_from(mid.0).unwrap_or(usize::MAX))?;
    (state.epoch == scratch.file_epoch).then_some(mid)
}

/// Clear per-file prefix state in O(1) without releasing cross-file caches.
pub(crate) fn clear_file(scratch: &mut PrefixScratch) {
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
pub(crate) fn end_file_and_shrink(scratch: &mut PrefixScratch) {
    clear_file(scratch);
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
pub(crate) fn clear_request(scratch: &mut PrefixScratch) {
    end_file_and_shrink(scratch);
    scratch.root_matchers.clear();
    scratch.root_cache_fp = PrefixFingerprint(0);
    scratch.dispatch_cache = PrefixKindDispatch::default();
}

impl<Owner: ObservationServicePort> PrefixServicePort for Owner {
    /// O(1) stop check returning `Presence::Present` iff `node` is proved empty by `PrefixScratch`.
    /// For deferred `Pending*` tree patterns with tiny anchors (`<= LAZY_STOP_ANCHOR_LIMIT`), evaluates
    /// lazily on demand and caches the result so dead rules short-circuit inside `StopsService`.
    fn is_known_empty<S>(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Presence
    where
        S: Tables,
    {
        let Some(mid) = active_node_matcher(program, node, buffers) else {
            return Presence::Absent;
        };
        let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
        let prefix = &program.as_ref().prefix;
        let Some(matcher) = prefix.matchers.get(idx) else {
            return Presence::Absent;
        };
        let Some(extent) =
            prefix_union::service::resolve_matcher_extent(prefix, matcher, &mut |rel| {
                inputs.native_extent(rel)
            })
        else {
            return Presence::Absent;
        };
        let status = buffers
            .scratch
            .prefix_ref()
            .and_then(|scratch| scratch.states.get(idx))
            .map_or(MatcherEvalStatus::Unevaluated, |state| state.status);
        match (status, extent) {
            (MatcherEvalStatus::EmptyOwn, NativeExtent::Own)
            | (MatcherEvalStatus::EmptyWhole, NativeExtent::Whole) => Presence::Present,
            (MatcherEvalStatus::PendingOwn, NativeExtent::Own)
            | (MatcherEvalStatus::PendingWhole, NativeExtent::Whole) => {
                let field_words = match inputs.field_words() {
                    crate::run::types::FieldWords::Fixed(words)
                    | crate::run::types::FieldWords::File(words) => words,
                };
                let pass_in = PrefixPassInput {
                    tree: inputs.tree(),
                    source: resources.source(),
                    kind_words: inputs.kind_words(),
                    field_words,
                    text_kinds: inputs.text_kinds(),
                };
                let budget = Some(Count::from(
                    prefix_pattern_eval::service::LAZY_STOP_ANCHOR_LIMIT,
                ));
                let pass =
                    prefix_match::factory::new(self.operation_observer(), inputs.tree_reader());
                let patterns = prefix_pattern_eval::factory::new(&pass);
                let tables = prefix_materialize::factory::new(&pass, &patterns);
                match &matcher.plan {
                    MatcherPlan::Union(_) => {
                        prefix_union::factory::new(self.operation_observer(), &patterns, &tables)
                            .eval_pending_union(
                                prefix,
                                mid,
                                &pass_in,
                                budget,
                                buffers.scratch.prefix_mut(),
                            );
                    }
                    MatcherPlan::TreePattern(_) | MatcherPlan::SingleNode { .. } => {
                        patterns.eval_pending_matcher(
                            prefix,
                            mid,
                            &pass_in,
                            budget,
                            buffers.scratch.prefix_mut(),
                        );
                    }
                }
                let after = buffers
                    .scratch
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

    /// Lazily materialize `node` from `PrefixScratch` on first demand inside `evaluate_demanded!`.
    fn try_materialize<S>(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<Option<NodeTable<TableHandle<S::Table>>>, OperatorFault>
    where
        S: Tables,
    {
        use instrumentation::Instruments as _;
        let crate::run::types::RunPhase::File(file) = inputs.phase() else {
            return Ok(None);
        };
        if buffers
            .scratch
            .prefix_ref()
            .is_none_or(|scratch| scratch.suspended_depth.0 != 0)
        {
            return Ok(None);
        }
        let prefix = &program.as_ref().prefix;
        let Some(binding) = prefix
            .node_to_binding
            .get(plan_index(node).0)
            .and_then(Option::as_ref)
        else {
            return Ok(None);
        };
        let kit = self.operation_observer();
        let pass = prefix_match::factory::new(kit, inputs.tree_reader());
        let patterns = prefix_pattern_eval::factory::new(&pass);
        let tables = prefix_materialize::factory::new(&pass, &patterns);
        let point = concat!(module_path!(), stringify!(::try_materialize)).into();
        let start = kit.enter(point);
        let answer = (|| {
            let mid = usize::try_from(binding.matcher.0).unwrap_or(usize::MAX);
            let Some(matcher) = prefix.matchers.get(mid) else {
                return Ok(None);
            };
            let Some(scratch) = buffers.scratch.prefix_ref() else {
                return Ok(None);
            };
            let Some(&entry) = scratch.states.get(mid) else {
                return Ok(None);
            };
            if entry.epoch != scratch.file_epoch
                || scratch.evaluated_fingerprint != prefix.fingerprint
            {
                return Ok(None);
            }
            let Some(extent) =
                prefix_union::service::resolve_matcher_extent(prefix, matcher, &mut |rel| {
                    inputs.native_extent(rel)
                })
            else {
                return Ok(None);
            };
            let columns = prefix_materialize::types::HitColumns {
                tree: inputs.tree(),
                kind_words: inputs.kind_words(),
                text_kinds: inputs.text_kinds(),
                field_words: match inputs.field_words() {
                    crate::run::types::FieldWords::Fixed(words)
                    | crate::run::types::FieldWords::File(words) => words,
                },
            };
            if let MatcherPlan::Union(branches) = &matcher.plan {
                if matches!(
                    (entry.status, extent),
                    (MatcherEvalStatus::EmptyOwn, NativeExtent::Own)
                        | (MatcherEvalStatus::EmptyWhole, NativeExtent::Whole)
                ) {
                    return Ok(Some(NodeTable::Empty));
                }
                if entry.status == MatcherEvalStatus::Fallback
                    || binding.mode != PrefixMaterializeMode::Direct
                {
                    return Ok(None);
                }
                let ctx = prefix_union::types::UnionMaterialize {
                    program,
                    node,
                    branches,
                    extent,
                    file,
                };
                return prefix_union::factory::new(kit, &patterns, &tables)
                    .materialize_union(&ctx, buffers, &columns, resources);
            }
            let source = prefix_materialize::types::MatchSource {
                file,
                extent,
                columns,
                initial: entry,
            };
            tables.materialize_prefix(program, node, buffers, source, resources)
        })();
        let outcome = match &answer {
            Ok(None) => stringify!(Fallback),
            Ok(Some(NodeTable::Empty)) => stringify!(Empty),
            Ok(Some(NodeTable::Materialized(_))) => stringify!(Materialized),
            Ok(Some(NodeTable::Absent)) => stringify!(Absent),
            Err(_fault) => stringify!(Failed),
        };
        kit.outcome(point, outcome.into());
        kit.leave(start, &[]);
        answer
    }
}
