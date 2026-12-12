//! Precomputation of static `StopFlags`, `StopDeps`, and frame-gate producer metadata.

use crate::compare::types::{Comparator, Membership, Scalar};
use crate::operator_catalog::collections::operators::select;
use crate::operator_catalog::concepts::arguments::types::FileDomain;
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::operator_catalog::types::{CountMark, CountedRows, OperatorCall};
use crate::prepare::concepts::demands::service::plan_index;
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::prepare::constants::{
    STOP_FLAG_BASE_FACT, STOP_FLAG_FACT_WORDS, STOP_FLAG_FILE, STOP_FLAG_KIND,
};
use crate::prepare::types::{
    BoundNode, BoundSource, PreparedProgram, Producer, StepScope, StopDeps, StopFlags, TreeForm,
};
use ryo_table::{CellKind, ColumnNumber};
use ryo_tree::Presence;

/// Statically resolved native tree backing for one operator source.
struct StaticTreeSource<'a> {
    /// Native tree form.
    form: TreeForm,
    /// Projected physical column ordinals.
    columns: &'a [ColumnNumber],
}

/// Reports whether any flag bit in `mask` is set on `flags`.
#[must_use = "Inspect presence before skipping a static stop check."]
pub(crate) const fn has_stop_flag(flags: StopFlags, mask: StopFlags) -> Presence {
    if (flags.0 & mask.0) != 0_u8 {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// The producer to inspect before opening the kernel for this node.
pub(crate) fn frame_gate_producer<'a>(
    program: &PreparedProgram,
    bound: &'a BoundNode,
) -> Option<&'a Producer> {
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
    if let OperatorCall::Intersection(arguments) | OperatorCall::Difference(arguments) = &bound.call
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
        && matches!(crate::prepare::service::call(program, *id), OperatorCall::Select(source) if source.count == CountMark::Counted)
    {
        return None;
    }
    bound.producers.first()
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::interface::StopMetadata for Owner
{
    fn populate_stop_metadata(&self, graph: &mut PreparedProgram) {
        use instrumentation::Instruments as _;
        let kit = self.operation_observer();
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
        for (bound, (stop_flags, stop_deps)) in graph.as_mut().nodes.iter_mut().zip(meta) {
            bound.stop_flags = stop_flags;
            bound.stop_deps = stop_deps;
        }
        kit.leave(
            start,
            &[instrumentation::MeasurementCount {
                name: crate::prepare::constants::ROWS_IN.into(),
                value: u64::try_from(count).unwrap_or(u64::MAX).into(),
            }],
        );
    }
}

/// Precompute the upstream producer dependency rule for `StopsService` emptiness propagation.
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
    match frame_gate_producer(program, bound) {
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
            let base = nodes.get(plan_index(*base_id).0)?;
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
    match &step.as_ref().as_ref().data {
        crate::kernels::concepts::recipe::types::BoundOperation::Select(selection) => {
            Some(select::item::condition(selection))
        }
        crate::kernels::concepts::recipe::types::BoundOperation::Read
        | crate::kernels::concepts::recipe::types::BoundOperation::Pattern(_)
        | crate::kernels::concepts::recipe::types::BoundOperation::Ranks(_)
        | crate::kernels::concepts::recipe::types::BoundOperation::Columns(_)
        | crate::kernels::concepts::recipe::types::BoundOperation::Rows(_) => None,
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
    if let Some(test) = select_condition(bound) {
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
