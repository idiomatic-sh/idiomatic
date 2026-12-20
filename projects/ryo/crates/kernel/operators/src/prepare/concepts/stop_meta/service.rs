//! Precomputation of static `StopFlags`, `StopDeps`, and frame-gate producer metadata.
use super::interface::StopMetaServicePort;
use crate::compare::types::{Comparator, Membership, Scalar};
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::{CountMark, CountedRows, FileDomain};
use crate::operator_catalog::concepts::select_execution::schema::Fallibility;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::constants::{
    STOP_FLAG_BASE_FACT, STOP_FLAG_FACT_WORDS, STOP_FLAG_FILE, STOP_FLAG_KIND,
};
use crate::prepare::schema::{FrameGate, StopMask};
use crate::prepare::types::PreparedNode;
use crate::prepare::types::PreparingGraph;
use crate::prepare::types::{
    BoundNode, BoundSource, PreparedProgram, Producer, StepScope, StopDeps, StopFlags, TreeForm,
};
use crate::steps::schema::NodeAddress;
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind;
use ryo_tree::tree_read::types::Presence;

/// Statically resolved native tree backing for one operator source.
struct StaticTreeSource<'a> {
    /// Native tree form.
    form: TreeForm,
    /// Projected physical column ordinals.
    columns: &'a [ColumnNumber],
}

/// Reports whether any flag bit in `mask` is set on `flags`.
impl From<StopMask> for Presence {
    fn from(StopMask(flags, mask): StopMask) -> Self {
        if (flags.0 & mask.0) != 0_u8 {
            Presence::Present
        } else {
            Presence::Absent
        }
    }
}
/// The producer to inspect before opening the kernel for this node.
impl<'a> From<FrameGate<'a>> for Option<&'a Producer> {
    fn from(FrameGate(program, bound): FrameGate<'a>) -> Self {
        if matches!(
            bound.call,
            OperatorCall::Select(_)
                | OperatorCall::AsOf(_)
                | OperatorCall::OrderedMatch(_)
                | OperatorCall::Union(_)
                | OperatorCall::Worklist(_)
                | OperatorCall::Rows(_)
                | OperatorCall::Base(_)
        ) {
            return None;
        }
        if let OperatorCall::Intersection(arguments) | OperatorCall::Difference(arguments) =
            &bound.call
        {
            let position = arguments
                .written_inputs
                .0
                .iter()
                .position(|step| *step == arguments.left)?;
            return bound.producers.get(position);
        }
        if let OperatorCall::GroupCount(arguments) = &bound.call
            && matches!(arguments.distinct, CountedRows::Every)
            && let Some(Producer::Node(id)) = bound.producers.first()
            && matches!(PreparedNode::from((program, *id)).call, OperatorCall::Select(source) if source.count == CountMark::Counted)
        {
            return None;
        }
        bound.producers.first()
    }
}
/// Precompute stop conditions for the selected execution plan.
pub(super) struct StopMetaService<I> {
    /// Records planning operations for this worker.
    instruments: I,
}
impl<I: Instruments> StopMetaService<I> {
    /// Install the selected planning dependencies.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> StopMetaServicePort for StopMetaService<I> {
    fn populate_stop_metadata(&self, graph: &mut PreparedProgram) {
        let kit = &self.instruments;
        let point = concat!(module_path!(), stringify!(::populate_stop_metadata)).into();
        let start = kit.enter(point);

        let count = graph.as_ref().nodes.len();
        let mut meta = Vec::with_capacity(count);
        {
            let nodes = &graph.as_ref().nodes;
            for bound in nodes {
                meta.push((
                    compute_stop_flags(nodes, bound),
                    compute_stop_deps(graph, bound),
                ));
            }
        }
        for (bound, (stop_flags, stop_deps)) in PreparingGraph::from(&mut *graph)
            .0
            .nodes
            .iter_mut()
            .zip(meta)
        {
            bound.stop_flags = stop_flags;
            bound.stop_deps = stop_deps;
        }
        kit.leave(
            start,
            &[MeasurementCount {
                name: crate::prepare::constants::ROWS_IN.into(),
                value: u64::try_from(count).unwrap_or(u64::MAX).into(),
            }],
        );
    }
}

/// Precompute the upstream producer dependency rule for propagating known emptiness.
fn compute_stop_deps(program: &PreparedProgram, bound: &BoundNode) -> StopDeps {
    if matches!(
        bound.call,
        OperatorCall::Select(_)
            | OperatorCall::AsOf(_)
            | OperatorCall::OrderedMatch(_)
            | OperatorCall::Intersection(_)
    ) {
        return pack_any_deps(bound.producers.iter().filter_map(|source| match source {
            Producer::Node(id) => Some(*id),
            Producer::Relation(_)
            | Producer::Frontier(_)
            | Producer::Hosted(_)
            | Producer::Supplied(_)
            | Producer::Observation(_) => None,
        }));
    }
    if matches!(bound.call, OperatorCall::Axis(_)) {
        return pack_any_deps(
            [bound.producers.first(), bound.producers.get(2)]
                .into_iter()
                .flatten()
                .filter_map(|source| match source {
                    Producer::Node(id) => Some(*id),
                    Producer::Relation(_)
                    | Producer::Frontier(_)
                    | Producer::Hosted(_)
                    | Producer::Supplied(_)
                    | Producer::Observation(_) => None,
                }),
        );
    }
    if matches!(bound.call, OperatorCall::Union(_)) {
        if bound.producers.is_empty() {
            return StopDeps::None;
        }
        let mut ids = Vec::with_capacity(bound.producers.len());
        for source in &bound.producers {
            match source {
                Producer::Node(id) => ids.push(*id),
                Producer::Relation(_)
                | Producer::Frontier(_)
                | Producer::Hosted(_)
                | Producer::Supplied(_)
                | Producer::Observation(_) => return StopDeps::None,
            }
        }
        return StopDeps::AllOf(ids.into_boxed_slice());
    }
    match Option::<&Producer>::from(FrameGate(program, bound)) {
        Some(Producer::Node(id)) => StopDeps::One(*id),
        Some(
            Producer::Relation(_)
            | Producer::Frontier(_)
            | Producer::Hosted(_)
            | Producer::Supplied(_)
            | Producer::Observation(_),
        )
        | None => StopDeps::None,
    }
}

/// Pack an `AnyOf` node dependency stream inline when length <= 2 to avoid heap allocations.
fn pack_any_deps(mut ids: impl Iterator<Item = PlanNodeId>) -> StopDeps {
    let Some(first) = ids.next() else {
        return StopDeps::None;
    };
    let Some(second) = ids.next() else {
        return StopDeps::One(first);
    };
    let Some(third) = ids.next() else {
        return StopDeps::AnyTwo(first, second);
    };
    let mut all = vec![first, second, third];
    all.extend(ids);
    StopDeps::AnyMany(all.into_boxed_slice())
}

/// Restore the physical native column underlying a projected or complete tree view.
fn physical_tree_column(columns: &[ColumnNumber], column: ColumnNumber) -> Option<ColumnNumber> {
    if columns.is_empty() {
        return Some(column);
    }
    let Ok(index) = usize::try_from(u32::from(column)) else {
        return None;
    };
    columns.get(index).copied()
}

/// Statically resolve whether `source` on `bound` can back a native tree scan at runtime.
fn static_tree_source<'a>(
    nodes: &'a [BoundNode],
    bound: &'a BoundNode,
    source: SourceOrdinal,
) -> Option<StaticTreeSource<'a>> {
    let idx = usize::from(source);
    match (bound.sources.get(idx), bound.producers.get(idx)) {
        (Some(BoundSource::Tree { form, columns, .. }), Some(Producer::Relation(_))) => {
            Some(StaticTreeSource {
                form: *form,
                columns,
            })
        }
        (Some(BoundSource::Node(base_id)), Some(Producer::Node(prod_id))) if base_id == prod_id => {
            let base = nodes.get(NodeAddress::from(*base_id).0)?;
            if !matches!(base.call, OperatorCall::Base(_))
                || base.fault.is_some()
                || base.lifetime != StepScope::PerFile
            {
                return None;
            }
            let ([BoundSource::Tree { form, columns, .. }], [Producer::Relation(_)]) =
                (base.sources.as_slice(), base.producers.as_slice())
            else {
                return None;
            };
            Some(StaticTreeSource {
                form: *form,
                columns,
            })
        }
        _ => None,
    }
}

/// Inspect a prepared `Select` node's bound predicate.
fn select_condition(bound: &BoundNode) -> Option<&Scalar> {
    let step = bound.binding.as_ref()?;
    match &step.as_ref().0.data {
        BoundOperation::Select(selection) => Some(&selection.condition),
        BoundOperation::Read
        | BoundOperation::Pattern(_)
        | BoundOperation::Ranks(_)
        | BoundOperation::Columns(_)
        | BoundOperation::Rows(_) => None,
    }
}

/// Compute static `StopFlags` for `bound` from its bound `Select` condition and producers.
fn compute_stop_flags(nodes: &[BoundNode], bound: &BoundNode) -> StopFlags {
    let mut flags = StopFlags(0_u8);
    if matches!(
        (&bound.call, bound.producers.as_slice()),
        (OperatorCall::Base(_), [Producer::Relation(_)])
    ) && !matches!(bound.sources.as_slice(), [BoundSource::Tree { .. }])
        && bound.source_shapes.len() == 1
    {
        flags.0 |= STOP_FLAG_BASE_FACT.0;
    }
    // A missing word cannot prove emptiness before a fallible operand runs.
    if let Some(test) = select_condition(bound)
        && Fallibility::from(test) == Fallibility::Pure
    {
        if has_file_stop(test, bound.profile.file_domain) == Presence::Present {
            flags.0 |= STOP_FLAG_FILE.0;
        }
        collect_symbol_leaf_flags(nodes, bound, test, &mut flags);
    }
    flags
}

/// Mirror `compare::service::row_column` statically to check whether `term` needs any row cell.
fn has_row_column(term: &Scalar, file_domain: FileDomain) -> Presence {
    match term {
        Scalar::Column(_, _, kind) => {
            if file_domain != FileDomain::SingleFileClean || *kind != CellKind::File {
                Presence::Present
            } else {
                Presence::Absent
            }
        }
        Scalar::Value(..) => Presence::Absent,
        Scalar::Compare(_, left, right) | Scalar::And(left, right) | Scalar::Or(left, right) => {
            if has_row_column(left, file_domain) == Presence::Present
                || has_row_column(right, file_domain) == Presence::Present
            {
                Presence::Present
            } else {
                Presence::Absent
            }
        }
        Scalar::Not(inner) | Scalar::Test(_, inner, _) | Scalar::MemberSet(inner, ..) => {
            has_row_column(inner, file_domain)
        }
        Scalar::Member(inner, items, _) => {
            if has_row_column(inner, file_domain) == Presence::Present
                || items
                    .iter()
                    .any(|item| has_row_column(item, file_domain) == Presence::Present)
            {
                Presence::Present
            } else {
                Presence::Absent
            }
        }
        Scalar::Call(_, items) | Scalar::RejectedPattern(_, _, items) => {
            if items
                .iter()
                .any(|item| has_row_column(item, file_domain) == Presence::Present)
            {
                Presence::Present
            } else {
                Presence::Absent
            }
        }
    }
}

/// Mirror `compare::service::file_rejection` statically to detect row-free top-level conjuncts.
fn has_file_stop(expr: &Scalar, file_domain: FileDomain) -> Presence {
    match expr {
        Scalar::And(left, right) => {
            if has_file_stop(left, file_domain) == Presence::Present
                || has_file_stop(right, file_domain) == Presence::Present
            {
                Presence::Present
            } else {
                Presence::Absent
            }
        }
        Scalar::Value(..) => Presence::Absent,
        term @ (Scalar::Column(..)
        | Scalar::Compare(..)
        | Scalar::Or(..)
        | Scalar::Not(_)
        | Scalar::Member(..)
        | Scalar::MemberSet(..)
        | Scalar::Test(..)
        | Scalar::RejectedPattern(..)
        | Scalar::Call(..)) => {
            if has_row_column(term, file_domain) == Presence::Absent {
                Presence::Present
            } else {
                Presence::Absent
            }
        }
    }
}

/// Classify a positive symbol leaf `(source, column)` into `STOP_FLAG_KIND` / `STOP_FLAG_FACT_WORDS`.
fn mark_leaf_source_flags(
    nodes: &[BoundNode],
    bound: &BoundNode,
    source: SourceOrdinal,
    column: ColumnNumber,
    flags: &mut StopFlags,
) {
    if let Some(resolved) = static_tree_source(nodes, bound, source) {
        let physical = physical_tree_column(resolved.columns, column);
        if resolved.form == TreeForm::Elements && physical == Some(1.into()) {
            flags.0 |= STOP_FLAG_KIND.0;
        }
        if resolved.form == TreeForm::Edges && physical == Some(3.into()) {
            flags.0 |= STOP_FLAG_FACT_WORDS.0;
        }
    }
    if matches!(
        bound.producers.get(usize::from(source)),
        Some(Producer::Relation(_))
    ) {
        flags.0 |= STOP_FLAG_FACT_WORDS.0;
    }
}

/// Walk positive symbol equality/membership leaves of `test` to set `STOP_FLAG_KIND` / `STOP_FLAG_FACT_WORDS`.
fn collect_symbol_leaf_flags(
    nodes: &[BoundNode],
    bound: &BoundNode,
    test: &Scalar,
    flags: &mut StopFlags,
) {
    match test {
        Scalar::And(left, right) | Scalar::Or(left, right) => {
            collect_symbol_leaf_flags(nodes, bound, left, flags);
            collect_symbol_leaf_flags(nodes, bound, right, flags);
        }
        Scalar::Compare(Comparator::Equal, left, right) => match (left.as_ref(), right.as_ref()) {
            (
                Scalar::Column(source, column, CellKind::Symbol),
                Scalar::Value(CellKind::Symbol, _),
            )
            | (
                Scalar::Value(CellKind::Symbol, _),
                Scalar::Column(source, column, CellKind::Symbol),
            ) => {
                mark_leaf_source_flags(nodes, bound, *source, *column, flags);
            }
            _ => {}
        },
        Scalar::Member(left, items, Membership::Inside)
            if let Scalar::Column(source, column, CellKind::Symbol) = left.as_ref() =>
        {
            if items.is_empty() {
                flags.0 |= STOP_FLAG_KIND.0 | STOP_FLAG_FACT_WORDS.0;
            } else if items
                .iter()
                .all(|item| matches!(item, Scalar::Value(CellKind::Symbol, _)))
            {
                mark_leaf_source_flags(nodes, bound, *source, *column, flags);
            } else {
                // Non-symbol items cannot prove emptiness via symbol kind or field tables.
            }
        }
        Scalar::MemberSet(left, CellKind::Symbol, set, Membership::Inside)
            if let Scalar::Column(source, column, CellKind::Symbol) = left.as_ref() =>
        {
            if set.words.is_empty() {
                flags.0 |= STOP_FLAG_KIND.0 | STOP_FLAG_FACT_WORDS.0;
            } else {
                mark_leaf_source_flags(nodes, bound, *source, *column, flags);
            }
        }
        Scalar::Column(..)
        | Scalar::Value(..)
        | Scalar::Compare(..)
        | Scalar::Not(_)
        | Scalar::Member(..)
        | Scalar::MemberSet(..)
        | Scalar::Test(..)
        | Scalar::RejectedPattern(..)
        | Scalar::Call(..) => {}
    }
}
