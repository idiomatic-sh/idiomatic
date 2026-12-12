//! Public and internal orchestration entry points for fused single-pass syntax prefix execution.

use super::constants::{SOFT_CAP_PREFIX_ACTIVE, SOFT_CAP_PREFIX_HITS};
use super::types::{MatcherEvalStatus, PrefixEpoch, PrefixKindDispatch, PrefixScratch};
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::demands::service::plan_index;
use crate::prepare::concepts::prefix::types::{PrefixFingerprint, PrefixMatcherId};
use crate::prepare::types::{Gate, PlanNodeId, PreparedProgram, Producer, RelationInput};
use crate::run::concepts::{prefix_eval, prefix_materialize, resources::interface::Resources};
use crate::run::interface::PlanInputs;
use crate::run::types::{FileBuffers, NativeExtent, NodeTable, PrefixPassInput, TableHandle};
use ryo_table::{Count, Tables};
use ryo_tree::{Presence, TreeRead};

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
    let scratch = &mut buffers.as_mut().prefix;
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
            if !found.contains(&mid) {
                found.push(mid);
            }
            if let Some(matcher) = prefix
                .matchers
                .get(usize::try_from(mid.0).unwrap_or(usize::MAX))
                && let crate::prepare::concepts::prefix::types::MatcherPlan::TreePattern(pattern) =
                    &matcher.plan
            {
                for node in &pattern.nodes {
                    if let Some(seed_mid) = node.seed
                        && !found.contains(&seed_mid)
                    {
                        found.push(seed_mid);
                    }
                }
            }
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
    let scratch = &mut buffers.as_mut().prefix;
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

/// Run the single-pass syntax prefix scan for all matchers previously activated via [`activate_root`].
pub fn execute_active_pass<S, T>(
    program: &PreparedProgram,
    input: &PrefixPassInput<'_, T>,
    resolve_extent: impl FnMut(RelationInput) -> NativeExtent,
    buffers: &mut FileBuffers<S>,
) where
    S: Tables,
    T: TreeRead,
{
    prefix_eval::service::run_active_pass(
        &program.as_ref().prefix,
        input,
        resolve_extent,
        &mut buffers.as_mut().prefix,
    );
}

/// Run the single-pass syntax prefix scan for an explicit slice of active `PlanNodeId`s.
pub fn run_prefix_pass<S, T>(
    program: &PreparedProgram,
    active_nodes: &[PlanNodeId],
    input: &PrefixPassInput<'_, T>,
    resolve_extent: impl FnMut(RelationInput) -> NativeExtent,
    buffers: &mut FileBuffers<S>,
) where
    S: Tables,
    T: TreeRead,
{
    let prefix = &program.as_ref().prefix;
    if prefix.matchers.is_empty() || active_nodes.is_empty() {
        return;
    }
    begin_active_selection(buffers);
    let scratch = &mut buffers.as_mut().prefix;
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
    execute_active_pass(program, input, resolve_extent, buffers);
}

/// O(1) stop check returning `Presence::Present` iff `node` is proved empty by `PrefixScratch`.
/// For deferred `Pending*` tree patterns with tiny anchors (`<= LAZY_STOP_ANCHOR_LIMIT`), evaluates
/// lazily on demand and caches the result so dead rules short-circuit inside `StopsService`.
pub(crate) fn is_known_empty<S>(
    program: &PreparedProgram,
    node: PlanNodeId,
    buffers: &mut FileBuffers<S>,
    inputs: &impl PlanInputs<S>,
    resources: &mut impl Resources,
) -> Presence
where
    S: Tables,
{
    let (mid, matcher_rel, edges_rel) = {
        let scratch = &buffers.as_ref().prefix;
        if scratch.suspended_depth.0 > 0 {
            return Presence::Absent;
        }
        let prefix = &program.as_ref().prefix;
        if scratch.evaluated_fingerprint != prefix.fingerprint {
            return Presence::Absent;
        }
        let Some(mid) = prefix
            .node_to_matcher
            .get(plan_index(node).0)
            .copied()
            .flatten()
        else {
            return Presence::Absent;
        };
        let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
        let (Some(matcher), Some(&state)) = (prefix.matchers.get(idx), scratch.states.get(idx))
        else {
            return Presence::Absent;
        };
        if state.epoch != scratch.file_epoch {
            return Presence::Absent;
        }
        (mid, matcher.relation, matcher.edges_relation)
    };
    let extent = match (
        inputs.native_extent(matcher_rel),
        edges_rel.map(|edge_rel| inputs.native_extent(edge_rel)),
    ) {
        (NativeExtent::Own, None | Some(NativeExtent::Own)) => NativeExtent::Own,
        (NativeExtent::Whole, None | Some(NativeExtent::Whole)) => NativeExtent::Whole,
        _ => return Presence::Absent,
    };
    let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
    let status = buffers
        .as_ref()
        .prefix
        .states
        .get(idx)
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
            crate::run::concepts::prefix_pattern_eval::service::eval_pending_matcher(
                &program.as_ref().prefix,
                mid,
                &pass_in,
                Some(Count::from(
                    crate::run::concepts::prefix_pattern_eval::service::LAZY_STOP_ANCHOR_LIMIT,
                )),
                &mut buffers.as_mut().prefix,
            );
            let after = buffers
                .as_ref()
                .prefix
                .states
                .get(idx)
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
pub(crate) fn try_materialize<S>(
    program: &PreparedProgram,
    node: PlanNodeId,
    buffers: &mut FileBuffers<S>,
    inputs: &impl PlanInputs<S>,
    resources: &mut impl Resources,
) -> Result<Option<NodeTable<TableHandle<S::Table>>>, OperatorFault>
where
    S: Tables,
{
    prefix_materialize::service::try_materialize(program, node, buffers, inputs, resources)
}

/// Clear per-file prefix state in O(1) without releasing cross-file caches.
pub(crate) fn clear_file(scratch: &mut PrefixScratch) {
    let _epoch = prefix_eval::service::bump_file_epoch(scratch);
    scratch.hit_positions.clear();
    scratch.multi_hits.clear();
    scratch.active_list.clear();
    scratch.kind_active.clear();
    scratch.pattern_active.clear();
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
