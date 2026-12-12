//! Per-operator locality classification for steps whose inputs are already classified.

use crate::expansion::service::shape;
use crate::expansion::types::Steps;
use crate::partition::concepts::anchors::service::{
    anchors, column_anchored, edge_keys_hold, is_file_hosted, is_wide_base, keys_hold,
    shape_has_anchor,
};
use crate::partition::concepts::anchors::types::{
    AnchorMode, AnchorStatus, BaseScope, HostedFileColumns,
};
use crate::partition::concepts::classify::types::{
    ClassifyContext, LiteralMix, LocalClassCandidate,
};
use crate::partition::concepts::columns::service::{
    equality_columns, flattened_condition, locality_at,
};
use crate::partition::concepts::columns::types::{EqualityPair, Locality};
use crate::partition::concepts::subtree::service::subtree_class_has_node_keys;
use crate::partition::concepts::subtree::types::NodeKeys;
use ryo_operators::{OperatorCall, SelectArguments, StepNumber};
use ryo_table::NameText;

/// Decide locality for one step whose inputs are already classified.
pub(crate) fn classify_step(
    ctx: &ClassifyContext<'_>,
    step: StepNumber,
    call: &OperatorCall,
    with_literals: LiteralMix,
) -> Locality {
    let steps = ctx.steps;
    let mode = ctx.mode;
    let is_local = match call {
        OperatorCall::Base(_) => {
            is_wide_base(steps, step, ctx.sliced_held) == BaseScope::Local
                || (is_file_hosted(steps, step) == HostedFileColumns::HasFileColumn
                    && !ctx.excluded.contains(&step))
        }
        OperatorCall::Rows(_) => false,
        OperatorCall::Select(select) => {
            return classify_select(steps, select, mode, ctx.local);
        }
        OperatorCall::Project(project) => {
            shape_has_anchor(shape(steps, step), mode) == AnchorStatus::Anchored
                || shape_has_anchor(shape(steps, project.from), mode) == AnchorStatus::Free
        }
        OperatorCall::Union(args) => {
            shape_has_anchor(shape(steps, args.left), mode) == AnchorStatus::Anchored
                && shape_has_anchor(shape(steps, args.right), mode) == AnchorStatus::Anchored
                && args.extra.iter().all(|&extra| {
                    shape_has_anchor(shape(steps, extra), mode) == AnchorStatus::Anchored
                })
        }
        OperatorCall::Difference(set) | OperatorCall::Intersection(set) => {
            shape_has_anchor(shape(steps, set.left), mode) == AnchorStatus::Anchored
                && shape_has_anchor(shape(steps, set.right), mode) == AnchorStatus::Anchored
        }
        OperatorCall::Antijoin(_) if with_literals == LiteralMix::LocalWithLiterals => true,
        OperatorCall::Antijoin(anti) => {
            keys_hold(steps, anti.left, &anti.left_on, mode) == AnchorStatus::Anchored
                && keys_hold(steps, anti.right, &anti.right_on, mode) == AnchorStatus::Anchored
        }
        OperatorCall::AsOf(as_of) => {
            keys_hold(steps, as_of.left, &as_of.left_on, mode) == AnchorStatus::Anchored
                && keys_hold(steps, as_of.right, &as_of.right_on, mode) == AnchorStatus::Anchored
        }
        OperatorCall::OrderedMatch(ordered) => {
            keys_hold(steps, ordered.left, &ordered.left_on, mode) == AnchorStatus::Anchored
                && keys_hold(steps, ordered.right, &ordered.right_on, mode)
                    == AnchorStatus::Anchored
        }
        OperatorCall::Order(args) => {
            keys_hold(steps, args.from, &args.keys, mode) == AnchorStatus::Anchored
        }
        OperatorCall::GroupCount(args) => {
            keys_hold(steps, args.from, &args.keys, mode) == AnchorStatus::Anchored
        }
        OperatorCall::GroupDigest(args) => {
            keys_hold(steps, args.from, &args.keys, mode) == AnchorStatus::Anchored
        }
        OperatorCall::GroupMin(args) | OperatorCall::GroupMax(args) => {
            keys_hold(steps, args.from, &args.keys, mode) == AnchorStatus::Anchored
        }
        OperatorCall::GroupOrdinal(args) => {
            keys_hold(steps, args.from, &args.keys, mode) == AnchorStatus::Anchored
        }
        OperatorCall::Rank(_)
        | OperatorCall::Extend(_)
        | OperatorCall::Capture(_)
        | OperatorCall::SpanBounds(_)
        | OperatorCall::SpanBetween(_)
        | OperatorCall::SourceMatches(_)
        | OperatorCall::RenderSyntax(_)
        | OperatorCall::FitsRendered(_)
        | OperatorCall::Words(_)
        | OperatorCall::Replace(_)
        | OperatorCall::Prefixes(_)
        | OperatorCall::Axis(_) => true,
        OperatorCall::Closure(_)
        | OperatorCall::Follow(_)
        | OperatorCall::Cycles(_)
        | OperatorCall::OrderedDfs(_)
        | OperatorCall::Worklist(_)
        | OperatorCall::SubtreeClass(_) => return classify_graph_step(ctx, step, call),
    };
    if is_local {
        Locality::Local
    } else {
        Locality::Wide
    }
}

/// Decide locality for graph traversal and subtree-class operators.
fn classify_graph_step(
    ctx: &ClassifyContext<'_>,
    step: StepNumber,
    call: &OperatorCall,
) -> Locality {
    let steps = ctx.steps;
    let mode = ctx.mode;
    let is_local = match call {
        OperatorCall::Closure(edge) | OperatorCall::Follow(edge) => {
            column_anchored(
                steps,
                edge.edges,
                NameText::from(edge.source.as_ref()),
                mode,
            ) == AnchorStatus::Anchored
                || edge_keys_hold(steps, edge.edges, &edge.keys, mode) == AnchorStatus::Anchored
        }
        OperatorCall::Cycles(cycles) => {
            column_anchored(
                steps,
                cycles.edges,
                NameText::from(cycles.source.as_ref()),
                mode,
            ) == AnchorStatus::Anchored
        }
        OperatorCall::OrderedDfs(dfs) => {
            anchored_graph_side(
                steps,
                mode,
                dfs.from,
                NameText::from(dfs.root.as_ref()),
                &dfs.keys,
            ) == AnchorStatus::Anchored
                && anchored_graph_side(
                    steps,
                    mode,
                    dfs.edges,
                    NameText::from(dfs.source.as_ref()),
                    &dfs.keys,
                ) == AnchorStatus::Anchored
        }
        OperatorCall::Worklist(wl) => {
            anchored_graph_side(
                steps,
                mode,
                wl.from,
                NameText::from(wl.root.as_ref()),
                &wl.root_keys,
            ) == AnchorStatus::Anchored
                && anchored_graph_side(
                    steps,
                    mode,
                    wl.edges,
                    NameText::from(wl.source.as_ref()),
                    &wl.edge_keys,
                ) == AnchorStatus::Anchored
        }
        OperatorCall::SubtreeClass(subtree) => {
            ctx.local_class == LocalClassCandidate::At(step)
                && subtree_class_has_node_keys(steps, subtree) == NodeKeys::AllNodes
        }
        OperatorCall::Antijoin(_)
        | OperatorCall::AsOf(_)
        | OperatorCall::Axis(_)
        | OperatorCall::Base(_)
        | OperatorCall::Capture(_)
        | OperatorCall::Difference(_)
        | OperatorCall::Extend(_)
        | OperatorCall::FitsRendered(_)
        | OperatorCall::GroupCount(_)
        | OperatorCall::GroupDigest(_)
        | OperatorCall::GroupMax(_)
        | OperatorCall::GroupMin(_)
        | OperatorCall::GroupOrdinal(_)
        | OperatorCall::Intersection(_)
        | OperatorCall::Order(_)
        | OperatorCall::OrderedMatch(_)
        | OperatorCall::Prefixes(_)
        | OperatorCall::Project(_)
        | OperatorCall::Rank(_)
        | OperatorCall::RenderSyntax(_)
        | OperatorCall::Replace(_)
        | OperatorCall::Rows(_)
        | OperatorCall::Select(_)
        | OperatorCall::SourceMatches(_)
        | OperatorCall::SpanBetween(_)
        | OperatorCall::SpanBounds(_)
        | OperatorCall::Union(_)
        | OperatorCall::Words(_) => false,
    };
    if is_local {
        Locality::Local
    } else {
        Locality::Wide
    }
}

/// Check whether one input side of a graph traversal is anchored by its endpoint or keys.
fn anchored_graph_side(
    steps: &Steps,
    mode: AnchorMode,
    input: StepNumber,
    endpoint: NameText<'_>,
    keys: &[ryo_table::ColumnName],
) -> AnchorStatus {
    if column_anchored(steps, input, endpoint, mode) == AnchorStatus::Anchored
        || keys_hold(steps, input, keys, mode) == AnchorStatus::Anchored
    {
        AnchorStatus::Anchored
    } else {
        AnchorStatus::Free
    }
}

/// Decide whether a select connects all its file-local sources via anchored equalities.
fn classify_select(
    steps: &Steps,
    select: &SelectArguments,
    mode: AnchorMode,
    local: &[Locality],
) -> Locality {
    if select.sources.len() < 2 {
        return Locality::Local;
    }
    let mut components: Vec<usize> = (0..select.sources.len()).collect();
    for term in flattened_condition(&select.condition) {
        let Some(EqualityPair { left, right }) = equality_columns(steps, select, term) else {
            continue;
        };
        if left.kind != right.kind || anchors(mode, left.kind) != AnchorStatus::Anchored {
            continue;
        }
        let Some(&left_comp) = components.get(usize::from(left.source)) else {
            continue;
        };
        let Some(&right_comp) = components.get(usize::from(right.source)) else {
            continue;
        };
        for comp in &mut components {
            if *comp == right_comp {
                *comp = left_comp;
            }
        }
    }
    let mut file_components = select
        .sources
        .iter()
        .zip(components)
        .filter_map(|(src, comp)| {
            (locality_at(local, src.step) == Locality::Local).then_some(comp)
        });
    let connected = file_components
        .next()
        .is_some_and(|root| file_components.all(|other| other == root));
    if connected {
        Locality::Local
    } else {
        Locality::Wide
    }
}
