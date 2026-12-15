//! Per-operator locality classification for steps whose inputs are already classified.
use super::interface::ClassifyServicePort;
use crate::expansion::service as expansion;
use crate::expansion::types::Steps;
use crate::partition::concepts::anchors::service as anchors_service;
use crate::partition::concepts::anchors::types::{
    AnchorMode, AnchorStatus, BaseScope, HostedFileColumns,
};
use crate::partition::concepts::classify::types::{
    ClassifyContext, LiteralMix, LocalClassCandidate,
};
use crate::partition::concepts::columns::service as columns;
use crate::partition::concepts::columns::types::{Constantness, EqualityPair, Locality};
use crate::partition::concepts::subtree::service as subtree;
use crate::partition::concepts::subtree::types::NodeKeys;
use crate::partition::types::BaseUse;
use instrumentation::Instruments;
use ryo_operators::{OperatorCall, SelectArguments, StepNumber};
use ryo_relations::catalog::types::Relation;
use ryo_table::table::types::{ColumnName, NameText};
use std::collections::BTreeSet;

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
            anchors_service::is_wide_base(steps, step, ctx.sliced_held) == BaseScope::Local
                || (anchors_service::is_file_hosted(steps, step)
                    == HostedFileColumns::HasFileColumn
                    && !ctx.excluded.contains(&step))
        }
        OperatorCall::Rows(_) => false,
        OperatorCall::Select(select) => {
            return classify_select(steps, select, mode, ctx.local);
        }
        OperatorCall::Project(project) => {
            anchors_service::shape_has_anchor(expansion::shape(steps, step), mode)
                == AnchorStatus::Anchored
                || anchors_service::shape_has_anchor(expansion::shape(steps, project.from), mode)
                    == AnchorStatus::Free
        }
        OperatorCall::Union(args) => {
            anchors_service::shape_has_anchor(expansion::shape(steps, args.left), mode)
                == AnchorStatus::Anchored
                && anchors_service::shape_has_anchor(expansion::shape(steps, args.right), mode)
                    == AnchorStatus::Anchored
                && args.extra.iter().all(|&extra| {
                    anchors_service::shape_has_anchor(expansion::shape(steps, extra), mode)
                        == AnchorStatus::Anchored
                })
        }
        OperatorCall::Difference(set) | OperatorCall::Intersection(set) => {
            anchors_service::shape_has_anchor(expansion::shape(steps, set.left), mode)
                == AnchorStatus::Anchored
                && anchors_service::shape_has_anchor(expansion::shape(steps, set.right), mode)
                    == AnchorStatus::Anchored
        }
        OperatorCall::Antijoin(_) if with_literals == LiteralMix::LocalWithLiterals => true,
        OperatorCall::Antijoin(anti) => {
            anchors_service::keys_hold(steps, anti.left, &anti.left_on, mode)
                == AnchorStatus::Anchored
                && anchors_service::keys_hold(steps, anti.right, &anti.right_on, mode)
                    == AnchorStatus::Anchored
        }
        OperatorCall::AsOf(as_of) => {
            anchors_service::keys_hold(steps, as_of.left, &as_of.left_on, mode)
                == AnchorStatus::Anchored
                && anchors_service::keys_hold(steps, as_of.right, &as_of.right_on, mode)
                    == AnchorStatus::Anchored
        }
        OperatorCall::OrderedMatch(ordered) => {
            anchors_service::keys_hold(steps, ordered.left, &ordered.left_on, mode)
                == AnchorStatus::Anchored
                && anchors_service::keys_hold(steps, ordered.right, &ordered.right_on, mode)
                    == AnchorStatus::Anchored
        }
        OperatorCall::Order(args) => {
            anchors_service::keys_hold(steps, args.from, &args.keys, mode) == AnchorStatus::Anchored
        }
        OperatorCall::GroupCount(args) => {
            anchors_service::keys_hold(steps, args.from, &args.keys, mode) == AnchorStatus::Anchored
        }
        OperatorCall::GroupDigest(args) => {
            anchors_service::keys_hold(steps, args.from, &args.keys, mode) == AnchorStatus::Anchored
        }
        OperatorCall::GroupMin(args) | OperatorCall::GroupMax(args) => {
            anchors_service::keys_hold(steps, args.from, &args.keys, mode) == AnchorStatus::Anchored
        }
        OperatorCall::GroupOrdinal(args) => {
            anchors_service::keys_hold(steps, args.from, &args.keys, mode) == AnchorStatus::Anchored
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
            anchors_service::column_anchored(
                steps,
                edge.edges,
                NameText::from(edge.source.as_ref()),
                mode,
            ) == AnchorStatus::Anchored
                || anchors_service::edge_keys_hold(steps, edge.edges, &edge.keys, mode)
                    == AnchorStatus::Anchored
        }
        OperatorCall::Cycles(cycles) => {
            anchors_service::column_anchored(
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
                && subtree::subtree_class_has_node_keys(steps, subtree) == NodeKeys::AllNodes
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
    keys: &[ColumnName],
) -> AnchorStatus {
    if anchors_service::column_anchored(steps, input, endpoint, mode) == AnchorStatus::Anchored
        || anchors_service::keys_hold(steps, input, keys, mode) == AnchorStatus::Anchored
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
    for term in columns::flattened_condition(&select.condition) {
        let Some(EqualityPair { left, right }) = columns::equality_columns(steps, select, term)
        else {
            continue;
        };
        if left.kind != right.kind
            || anchors_service::anchors(mode, left.kind) != AnchorStatus::Anchored
        {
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
            (columns::locality_at(local, src.step) == Locality::Local).then_some(comp)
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

/// Classify a complete topological pass, including propagation of literal inputs.
#[derive(Debug)]
pub(super) struct ClassifyService<I> {
    /// Shared with the fixed-point solver.
    instruments: I,
}
impl<I: Instruments> ClassifyService<I> {
    /// Bind the supplied recorder and direct collaborators.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> ClassifyServicePort for ClassifyService<I> {
    /// Classify every step in topological order as [`Locality::Local`] or [`Locality::Wide`].
    fn classify(
        &self,
        steps: &Steps,
        mode: AnchorMode,
        sliced_held: &[Relation],
        excluded: &BTreeSet<StepNumber>,
        local_class: LocalClassCandidate,
    ) -> Vec<Locality> {
        let point = concat!(module_path!(), stringify!(::classify)).into();
        self.instruments.measure(point, || {
            let count = expansion::calls(steps).len();
            let mut local = Vec::with_capacity(count);
            let mut literal = Vec::with_capacity(count);
            for (place, call) in expansion::calls(steps).iter().enumerate() {
                let step_num = StepNumber::from(place);
                let step_inputs = columns::step_inputs_of(steps, step_num);
                let constant_base = is_constant_host_base(steps, step_num, mode);
                let constant = if matches!(call, OperatorCall::Rows(_))
                    || constant_base == Constantness::Constant
                    || (!step_inputs.is_empty()
                        && step_inputs.iter().all(|&src| {
                            columns::constant_at(&literal, src) == Constantness::Constant
                        })
                        && is_literal_preserving_op(call) == Constantness::Constant)
                {
                    Constantness::Constant
                } else {
                    Constantness::Varied
                };
                literal.push(constant);
                let local_inputs = step_inputs
                    .iter()
                    .all(|&src| columns::locality_at(&local, src) == Locality::Local);
                let with_literals = is_local_with_literals(call, step_inputs, &local, &literal);
                let here = if constant == Constantness::Constant
                    || !(local_inputs || with_literals == LiteralMix::LocalWithLiterals)
                {
                    Locality::Wide
                } else {
                    let ctx = ClassifyContext {
                        steps,
                        mode,
                        sliced_held,
                        excluded,
                        local_class,
                        local: &local,
                    };
                    classify_step(&ctx, step_num, call, with_literals)
                };
                local.push(here);
            }
            local
        })
    }
}

/// Report whether a base step is a host table carrying no file-anchoring columns.
fn is_constant_host_base(steps: &Steps, step: StepNumber, mode: AnchorMode) -> Constantness {
    let is_hosted = expansion::bases(steps, step)
        .iter()
        .any(|base| matches!(base, BaseUse::Hosted { .. }));
    let unanchored = columns::shape_columns(expansion::shape(steps, step))
        .iter()
        .all(|col| anchors_service::anchors(mode, col.kind) == AnchorStatus::Free);
    if is_hosted && unanchored {
        Constantness::Constant
    } else {
        Constantness::Varied
    }
}

/// Report whether an operator preserves source-independent literal status.
const fn is_literal_preserving_op(call: &OperatorCall) -> Constantness {
    match call {
        OperatorCall::Select(_)
        | OperatorCall::Project(_)
        | OperatorCall::Extend(_)
        | OperatorCall::Union(_)
        | OperatorCall::Difference(_)
        | OperatorCall::Intersection(_) => Constantness::Constant,
        OperatorCall::Antijoin(_)
        | OperatorCall::AsOf(_)
        | OperatorCall::Axis(_)
        | OperatorCall::Base(_)
        | OperatorCall::Capture(_)
        | OperatorCall::Closure(_)
        | OperatorCall::Cycles(_)
        | OperatorCall::FitsRendered(_)
        | OperatorCall::Follow(_)
        | OperatorCall::GroupCount(_)
        | OperatorCall::GroupDigest(_)
        | OperatorCall::GroupMax(_)
        | OperatorCall::GroupMin(_)
        | OperatorCall::GroupOrdinal(_)
        | OperatorCall::Order(_)
        | OperatorCall::OrderedDfs(_)
        | OperatorCall::OrderedMatch(_)
        | OperatorCall::Prefixes(_)
        | OperatorCall::Rank(_)
        | OperatorCall::RenderSyntax(_)
        | OperatorCall::Replace(_)
        | OperatorCall::Rows(_)
        | OperatorCall::SourceMatches(_)
        | OperatorCall::SpanBetween(_)
        | OperatorCall::SpanBounds(_)
        | OperatorCall::SubtreeClass(_)
        | OperatorCall::Words(_)
        | OperatorCall::Worklist(_) => Constantness::Varied,
    }
}

/// Report whether a select or antijoin combines file-local inputs with literal relations.
fn is_local_with_literals(
    call: &OperatorCall,
    inputs: &[StepNumber],
    local: &[Locality],
    literal: &[Constantness],
) -> LiteralMix {
    let mixed = if let OperatorCall::Select(_) = call {
        inputs
            .iter()
            .any(|&src| columns::locality_at(local, src) == Locality::Local)
            && inputs.iter().all(|&src| {
                columns::locality_at(local, src) == Locality::Local
                    || columns::constant_at(literal, src) == Constantness::Constant
            })
    } else if let OperatorCall::Antijoin(anti) = call {
        columns::locality_at(local, anti.left) == Locality::Local
            && columns::constant_at(literal, anti.right) == Constantness::Constant
    } else {
        false
    };
    if mixed {
        LiteralMix::LocalWithLiterals
    } else {
        LiteralMix::Other
    }
}
