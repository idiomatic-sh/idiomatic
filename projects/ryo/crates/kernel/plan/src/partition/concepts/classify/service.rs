//! Per-operator locality classification for steps whose inputs are already classified.
use crate::partition::concepts::subtree::interface::SubtreeServicePort;

use crate::partition::concepts::columns::interface::ColumnsServicePort;

use crate::partition::concepts::anchors::interface::AnchorsServicePort;

use super::interface::ClassifyServicePort;
use crate::expansion::types::BaseUses;
use crate::expansion::types::Steps;

use crate::partition::concepts::anchors::types::{
    AnchorMode, AnchorStatus, BaseScope, HostedFileColumns,
};
use crate::partition::concepts::classify::types::{
    ClassifyContext, LiteralMix, LocalClassCandidate,
};

use crate::partition::concepts::columns::types::{Constantness, EqualityPair, Locality};

use crate::partition::concepts::subtree::types::NodeKeys;
use crate::partition::types::BaseUse;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::NameText;
use std::collections::BTreeSet;

/// Classify a complete topological pass, including propagation of literal inputs.
#[derive(Debug)]
pub(super) struct ClassifyService<I, AnchorsOps, ColumnsOps, SubtreeOps> {
    /// Selected anchors operations.
    anchors: AnchorsOps,
    /// Selected columns operations.
    columns: ColumnsOps,
    /// Selected subtree operations.
    subtree: SubtreeOps,

    /// Shared with the fixed-point solver.
    instruments: I,
}
impl<
    AnchorsOps: AnchorsServicePort,
    ColumnsOps: ColumnsServicePort,
    SubtreeOps: SubtreeServicePort,
    I: Instruments,
> ClassifyService<I, AnchorsOps, ColumnsOps, SubtreeOps>
{
    /// Bind the supplied recorder and direct collaborators.
    pub(super) const fn new(
        anchors: AnchorsOps,
        columns: ColumnsOps,
        subtree: SubtreeOps,
        instruments: I,
    ) -> Self {
        Self {
            anchors,
            columns,
            subtree,
            instruments,
        }
    }
}

impl<
    AnchorsOps: AnchorsServicePort,
    ColumnsOps: ColumnsServicePort,
    SubtreeOps: SubtreeServicePort,
    I: Instruments,
> ClassifyServicePort for ClassifyService<I, AnchorsOps, ColumnsOps, SubtreeOps>
{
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
            let count = steps[..].len();
            let mut local = Vec::with_capacity(count);
            let mut literal = Vec::with_capacity(count);
            for (place, call) in steps[..].iter().enumerate() {
                let step_num = StepNumber::from(place);
                let step_inputs = self.columns.step_inputs_of(steps, step_num);
                let constant_base = self.is_constant_host_base(steps, step_num, mode);
                let constant = if matches!(call, OperatorCall::Rows(_))
                    || constant_base == Constantness::Constant
                    || (!step_inputs.is_empty()
                        && step_inputs.iter().all(|&src| {
                            self.columns.constant_at(&literal, src) == Constantness::Constant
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
                    .all(|&src| self.columns.locality_at(&local, src) == Locality::Local);
                let with_literals =
                    self.is_local_with_literals(call, step_inputs, &local, &literal);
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
                    self.classify_step(&ctx, step_num, call, with_literals)
                };
                local.push(here);
            }
            local
        })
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

impl<
    AnchorsOps: AnchorsServicePort,
    ColumnsOps: ColumnsServicePort,
    SubtreeOps: SubtreeServicePort,
    I: Instruments,
> ClassifyService<I, AnchorsOps, ColumnsOps, SubtreeOps>
{
    /// Decide locality for one step whose inputs are already classified.
    fn classify_step(
        &self,
        ctx: &ClassifyContext<'_>,
        step: StepNumber,
        call: &OperatorCall,
        with_literals: LiteralMix,
    ) -> Locality {
        let steps = ctx.steps;
        let mode = ctx.mode;
        let is_local = match call {
            OperatorCall::Base(_) => {
                self.anchors.is_wide_base(steps, step, ctx.sliced_held) == BaseScope::Local
                    || (self.anchors.is_file_hosted(steps, step)
                        == HostedFileColumns::HasFileColumn
                        && !ctx.excluded.contains(&step))
            }
            OperatorCall::Rows(_) => false,
            OperatorCall::Select(select) => {
                return self.classify_select(steps, select, mode, ctx.local);
            }
            OperatorCall::Project(project) => {
                self.anchors.shape_has_anchor(&steps[step], mode) == AnchorStatus::Anchored
                    || self.anchors.shape_has_anchor(&steps[project.from], mode)
                        == AnchorStatus::Free
            }
            OperatorCall::Union(args) => {
                self.anchors.shape_has_anchor(&steps[args.left], mode) == AnchorStatus::Anchored
                    && self.anchors.shape_has_anchor(&steps[args.right], mode)
                        == AnchorStatus::Anchored
                    && args.extra.iter().all(|&extra| {
                        self.anchors.shape_has_anchor(&steps[extra], mode) == AnchorStatus::Anchored
                    })
            }
            OperatorCall::Difference(set) | OperatorCall::Intersection(set) => {
                self.anchors.shape_has_anchor(&steps[set.left], mode) == AnchorStatus::Anchored
                    && self.anchors.shape_has_anchor(&steps[set.right], mode)
                        == AnchorStatus::Anchored
            }
            OperatorCall::Antijoin(_) if with_literals == LiteralMix::LocalWithLiterals => true,
            OperatorCall::Antijoin(anti) => {
                self.anchors
                    .keys_hold(steps, anti.left, &anti.left_on, mode)
                    == AnchorStatus::Anchored
                    && self
                        .anchors
                        .keys_hold(steps, anti.right, &anti.right_on, mode)
                        == AnchorStatus::Anchored
            }
            OperatorCall::AsOf(as_of) => {
                self.anchors
                    .keys_hold(steps, as_of.left, &as_of.left_on, mode)
                    == AnchorStatus::Anchored
                    && self
                        .anchors
                        .keys_hold(steps, as_of.right, &as_of.right_on, mode)
                        == AnchorStatus::Anchored
            }
            OperatorCall::OrderedMatch(ordered) => {
                self.anchors
                    .keys_hold(steps, ordered.left, &ordered.left_on, mode)
                    == AnchorStatus::Anchored
                    && self
                        .anchors
                        .keys_hold(steps, ordered.right, &ordered.right_on, mode)
                        == AnchorStatus::Anchored
            }
            OperatorCall::Order(args) => {
                self.anchors.keys_hold(steps, args.from, &args.keys, mode) == AnchorStatus::Anchored
            }
            OperatorCall::GroupCount(args) => {
                self.anchors.keys_hold(steps, args.from, &args.keys, mode) == AnchorStatus::Anchored
            }
            OperatorCall::GroupDigest(args) => {
                self.anchors.keys_hold(steps, args.from, &args.keys, mode) == AnchorStatus::Anchored
            }
            OperatorCall::GroupMin(args) | OperatorCall::GroupMax(args) => {
                self.anchors.keys_hold(steps, args.from, &args.keys, mode) == AnchorStatus::Anchored
            }
            OperatorCall::GroupOrdinal(args) => {
                self.anchors.keys_hold(steps, args.from, &args.keys, mode) == AnchorStatus::Anchored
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
            | OperatorCall::SubtreeClass(_) => return self.classify_graph_step(ctx, step, call),
        };
        if is_local {
            Locality::Local
        } else {
            Locality::Wide
        }
    }
    /// Decide locality for graph traversal and subtree-class operators.
    fn classify_graph_step(
        &self,
        ctx: &ClassifyContext<'_>,
        step: StepNumber,
        call: &OperatorCall,
    ) -> Locality {
        let steps = ctx.steps;
        let mode = ctx.mode;
        let is_local = match call {
            OperatorCall::Closure(edge) | OperatorCall::Follow(edge) => {
                self.anchors.column_anchored(
                    steps,
                    edge.edges,
                    NameText::from(edge.source.as_ref()),
                    mode,
                ) == AnchorStatus::Anchored
                    || self
                        .anchors
                        .edge_keys_hold(steps, edge.edges, &edge.keys, mode)
                        == AnchorStatus::Anchored
            }
            OperatorCall::Cycles(cycles) => {
                self.anchors.column_anchored(
                    steps,
                    cycles.edges,
                    NameText::from(cycles.source.as_ref()),
                    mode,
                ) == AnchorStatus::Anchored
            }
            OperatorCall::OrderedDfs(dfs) => {
                self.anchored_graph_side(
                    steps,
                    mode,
                    dfs.from,
                    NameText::from(dfs.root.as_ref()),
                    &dfs.keys,
                ) == AnchorStatus::Anchored
                    && self.anchored_graph_side(
                        steps,
                        mode,
                        dfs.edges,
                        NameText::from(dfs.source.as_ref()),
                        &dfs.keys,
                    ) == AnchorStatus::Anchored
            }
            OperatorCall::Worklist(wl) => {
                self.anchored_graph_side(
                    steps,
                    mode,
                    wl.from,
                    NameText::from(wl.root.as_ref()),
                    &wl.root_keys,
                ) == AnchorStatus::Anchored
                    && self.anchored_graph_side(
                        steps,
                        mode,
                        wl.edges,
                        NameText::from(wl.source.as_ref()),
                        &wl.edge_keys,
                    ) == AnchorStatus::Anchored
            }
            OperatorCall::SubtreeClass(subtree) => {
                ctx.local_class == LocalClassCandidate::At(step)
                    && self.subtree.subtree_class_has_node_keys(steps, subtree)
                        == NodeKeys::AllNodes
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
        &self,
        steps: &Steps,
        mode: AnchorMode,
        input: StepNumber,
        endpoint: NameText<'_>,
        keys: &[ColumnName],
    ) -> AnchorStatus {
        if self.anchors.column_anchored(steps, input, endpoint, mode) == AnchorStatus::Anchored
            || self.anchors.keys_hold(steps, input, keys, mode) == AnchorStatus::Anchored
        {
            AnchorStatus::Anchored
        } else {
            AnchorStatus::Free
        }
    }
    /// Decide whether a select connects all its file-local sources via anchored equalities.
    fn classify_select(
        &self,
        steps: &Steps,
        select: &SelectArguments,
        mode: AnchorMode,
        local: &[Locality],
    ) -> Locality {
        if select.sources.len() < 2 {
            return Locality::Local;
        }
        let mut components: Vec<usize> = (0..select.sources.len()).collect();
        for term in self.columns.flattened_condition(&select.condition) {
            let Some(EqualityPair { left, right }) =
                self.columns.equality_columns(steps, select, term).ok()
            else {
                continue;
            };
            if left.kind != right.kind
                || self.anchors.anchors(mode, left.kind) != AnchorStatus::Anchored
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
        let mut file_components =
            select
                .sources
                .iter()
                .zip(components)
                .filter_map(|(src, comp)| {
                    (self.columns.locality_at(local, src.step) == Locality::Local).then_some(comp)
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
    /// Report whether a base step is a host table carrying no file-anchoring columns.
    fn is_constant_host_base(
        &self,
        steps: &Steps,
        step: StepNumber,
        mode: AnchorMode,
    ) -> Constantness {
        let is_hosted = steps[BaseUses(step)]
            .iter()
            .any(|base| matches!(base, BaseUse::Hosted { .. }));
        let unanchored = self
            .columns
            .shape_columns(&steps[step])
            .iter()
            .all(|col| self.anchors.anchors(mode, col.kind) == AnchorStatus::Free);
        if is_hosted && unanchored {
            Constantness::Constant
        } else {
            Constantness::Varied
        }
    }
    /// Report whether a select or antijoin combines file-local inputs with literal relations.
    fn is_local_with_literals(
        &self,
        call: &OperatorCall,
        inputs: &[StepNumber],
        local: &[Locality],
        literal: &[Constantness],
    ) -> LiteralMix {
        let mixed = if let OperatorCall::Select(_) = call {
            inputs
                .iter()
                .any(|&src| self.columns.locality_at(local, src) == Locality::Local)
                && inputs.iter().all(|&src| {
                    self.columns.locality_at(local, src) == Locality::Local
                        || self.columns.constant_at(literal, src) == Constantness::Constant
                })
        } else if let OperatorCall::Antijoin(anti) = call {
            self.columns.locality_at(local, anti.left) == Locality::Local
                && self.columns.constant_at(literal, anti.right) == Constantness::Constant
        } else {
            false
        };
        if mixed {
            LiteralMix::LocalWithLiterals
        } else {
            LiteralMix::Other
        }
    }
}
