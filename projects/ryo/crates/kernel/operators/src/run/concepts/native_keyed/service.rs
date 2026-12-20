//! Resolve native tree join keys against the driver's borrowed columns, then project matching tree rows in element order.
use super::interface::{NativeKeyedServicePort, NativePartnerProbeServicePort};
use super::schema::{
    BucketedReader, BucketedScan, KeyProbeResult, NativePartner, ResolvedTreeSource, TreeSource,
};
use crate::compare::types::{Comparator, Scalar};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::kernels::types::BoundCondition;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::collections::operators::select::types::{
    CrossEqualityKey, Fallibility, SelectPlan,
};
use crate::operator_catalog::concepts::paired_columns::schema::RowNumbers;
use crate::operator_catalog::concepts::select_execution::schema::Conjuncts;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{
    BoundNode, BoundSource, PreparedProgram, Producer, StepScope, TreeForm,
};
use crate::run::concepts::input_store::interface::InputStoreServicePort as _;
use crate::run::concepts::inputs::schema::InputCount;
use crate::run::concepts::native_probe::interface::NativeProbeServicePort;
use crate::run::concepts::native_rows::interface::NativeRowsServicePort as _;
use crate::run::concepts::native_tables::interface::{NativeReadPolicy, NativeTablesServicePort};
use crate::run::concepts::native_tables::schema::{BucketBudget, NativeProjection};
use crate::run::concepts::native_tables::schema::{BucketMaterialize, BucketScan, BucketedTable};
use crate::run::types::{ColumnMask, FrameSlot};
use crate::run::types::{NativeExtent, NodeTable, RunPhase, WorkerStorage, WriterSlot};
use crate::steps::schema::NodeAddress;
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use instrumentation::Instruments;
use rustc_hash::FxHashSet;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count, Position};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::tree_read::types::{Element, FileSummary};
use std::cell::OnceCell;

/// An equality between one driver column and a projected native column.
#[derive(Clone, Copy)]
struct JoinedColumn {
    /// Column read from each row of the driving table.
    driver: ColumnNumber,
    /// Ordinal in the original native relation.
    native: ColumnNumber,
    /// Shared cell kind of both columns.
    kind: CellKind,
}

/// Resolve one equality between the two sources, including projected native column order.
fn column(
    condition: &Scalar,
    partner: SourceOrdinal,
    projection: &[ColumnNumber],
) -> Option<JoinedColumn> {
    let Scalar::Compare(Comparator::Equal, left, right) = condition else {
        return None;
    };
    for (native, driver) in [
        (left.as_ref(), right.as_ref()),
        (right.as_ref(), left.as_ref()),
    ] {
        if let (Scalar::Column(owner, at, kind), Scalar::Column(other, from, other_kind)) =
            (native, driver)
            && *owner == partner
            && usize::from(*other) == 1 - usize::from(partner)
            && kind == other_kind
        {
            let physical = if projection.is_empty() {
                *at
            } else {
                let Ok(index) = usize::try_from(u32::from(*at)) else {
                    return None;
                };
                *projection.get(index)?
            };
            return Some(JoinedColumn {
                driver: *from,
                native: physical,
                kind: *kind,
            });
        }
    }
    None
}

/// Registered native keys use the original physical ordinals, even for a reordered consumer view.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Probe {
    /// Direct element ID or child ID.
    Element(ColumnNumber),
    /// All child rows for this parent ID.
    Parent(ColumnNumber),
    /// Exact source span, optionally constrained to the current file.
    Span {
        /// Encoded start and end in the driver.
        span: ColumnNumber,
        /// Driving file column when the predicate also contains file equality.
        file: Option<ColumnNumber>,
    },
}

/// Choose the highest-selectivity native probe across ALL top-level `Scalar::And` conjuncts.
pub(super) struct ProbeQuery<'a>(
    pub TreeForm,
    pub &'a Scalar,
    pub SourceOrdinal,
    pub &'a [ColumnNumber],
);
impl From<ProbeQuery<'_>> for Option<Probe> {
    fn from(ProbeQuery(form, condition, partner, projection): ProbeQuery<'_>) -> Self {
        if Fallibility::from(condition) == Fallibility::Fallible {
            return None;
        }
        let Conjuncts(conjuncts) = Conjuncts::from(condition);
        let mut element = None;
        let mut parent = None;
        let mut span = None;
        let mut file = None;
        for conjunct in conjuncts {
            let Some(key) = column(conjunct, partner, projection) else {
                continue;
            };
            match (form, u32::from(key.native), key.kind) {
                (TreeForm::Elements | TreeForm::Places, 0, CellKind::Node)
                | (TreeForm::Edges, 1, CellKind::Node)
                    if element.is_none() =>
                {
                    element = Some(key.driver);
                }
                (TreeForm::Edges, 0, CellKind::Node) if parent.is_none() => {
                    parent = Some(key.driver);
                }
                (TreeForm::Elements, 4, CellKind::Span) | (TreeForm::Places, 2, CellKind::Span)
                    if span.is_none() =>
                {
                    span = Some(key.driver);
                }
                (TreeForm::Elements, 3, CellKind::File) | (TreeForm::Places, 1, CellKind::File)
                    if file.is_none() =>
                {
                    file = Some(key.driver);
                }
                _ => {}
            }
        }
        if let Some(driver) = element {
            return Some(Probe::Element(driver));
        }
        if let Some(span_driver) = span {
            return Some(Probe::Span {
                span: span_driver,
                file,
            });
        }
        parent.map(Probe::Parent)
    }
}

/// Select the highest-selectivity native probe from precomputed cross-source equalities.
fn probe_from_equalities(
    form: TreeForm,
    equalities: &[CrossEqualityKey],
    partner: SourceOrdinal,
    projection: &[ColumnNumber],
) -> Option<Probe> {
    let partner_is_right = usize::from(partner) == 1;
    let mut element = None;
    let mut parent = None;
    let mut span = None;
    let mut file = None;
    for eq in equalities {
        let (native_col, driver_col) = if partner_is_right {
            (eq.right, eq.left)
        } else {
            (eq.left, eq.right)
        };
        let physical = if projection.is_empty() {
            native_col
        } else {
            let Ok(index) = usize::try_from(u32::from(native_col)) else {
                continue;
            };
            let Some(&col) = projection.get(index) else {
                continue;
            };
            col
        };
        match (form, u32::from(physical), eq.kind) {
            (TreeForm::Elements | TreeForm::Places, 0, CellKind::Node)
            | (TreeForm::Edges, 1, CellKind::Node)
                if element.is_none() =>
            {
                element = Some(driver_col);
            }
            (TreeForm::Edges, 0, CellKind::Node) if parent.is_none() => {
                parent = Some(driver_col);
            }
            (TreeForm::Elements, 4, CellKind::Span) | (TreeForm::Places, 2, CellKind::Span)
                if span.is_none() =>
            {
                span = Some(driver_col);
            }
            (TreeForm::Elements, 3, CellKind::File) | (TreeForm::Places, 1, CellKind::File)
                if file.is_none() =>
            {
                file = Some(driver_col);
            }
            _ => {}
        }
    }
    if let Some(driver) = element {
        return Some(Probe::Element(driver));
    }
    if let Some(span_driver) = span {
        return Some(Probe::Span {
            span: span_driver,
            file,
        });
    }
    parent.map(Probe::Parent)
}

/// Logical column ordinal holding `target_physical` within a native projection.
fn logical_bucket_column(
    form: TreeForm,
    columns: &[ColumnNumber],
    width: usize,
) -> Option<ColumnNumber> {
    let target_physical: ColumnNumber = match form {
        TreeForm::Elements => 1_u32.into(),
        TreeForm::Edges => 3_u32.into(),
        TreeForm::Places | TreeForm::TokenLinks => return None,
    };
    if columns.is_empty() {
        let idx = usize::try_from(u32::from(target_physical)).unwrap_or(usize::MAX);
        (idx < width).then_some(target_physical)
    } else if let Some(pos) = columns.iter().position(|&col| col == target_physical)
        && let Ok(col) = u32::try_from(pos)
    {
        Some(ColumnNumber::from(col))
    } else {
        None
    }
}

/// Look up precomputed bucket literals for `(ordinal, logical_column)` in `plan`.
fn plan_bucket_words(
    plan: &SelectPlan,
    ordinal: SourceOrdinal,
    logical_column: ColumnNumber,
) -> Option<&[crate::compare::types::LiteralWord]> {
    plan.bucket_constraints
        .iter()
        .find(|entry| entry.source == ordinal && entry.column == logical_column)
        .map(|entry| entry.words.as_ref())
}
impl<'p, 'b, T, P>
    From<(
        &'p PreparedProgram,
        &'b WorkerStorage<T, P>,
        &'p BoundNode,
        SourceOrdinal,
    )> for TreeSource<'p, 'b, T>
{
    fn from(
        (program, scratch, node, ordinal): (
            &'p PreparedProgram,
            &'b WorkerStorage<T, P>,
            &'p BoundNode,
            SourceOrdinal,
        ),
    ) -> Self {
        let idx = usize::from(ordinal);
        match (node.sources.get(idx), node.producers.get(idx)) {
            (Some(BoundSource::Tree { form, columns, .. }), Some(Producer::Relation(relation))) => {
                Self::Resolved(ResolvedTreeSource {
                    relation: *relation,
                    form: *form,
                    columns,
                    cached: None,
                })
            }
            (Some(BoundSource::Node(base_id)), Some(Producer::Node(prod_id)))
                if base_id == prod_id =>
            {
                let base_idx = NodeAddress::from(*base_id).0;
                if matches!(
                    scratch.constants.get(base_id),
                    Some(NodeTable::Materialized(_) | NodeTable::Empty)
                ) {
                    return Self::Deferred;
                }
                let slot_idx = usize::try_from(
                    FrameSlot::from((&scratch.coloring, &scratch.protected, *base_id)).0,
                )
                .unwrap_or(usize::MAX);
                let cached = match scratch.frame.get(slot_idx) {
                    Some(entry) if entry.owner == *base_id => match &entry.value {
                        NodeTable::Absent => None,
                        NodeTable::Empty => return Self::Deferred,
                        NodeTable::Materialized(handle) => Some(handle.as_ref()),
                    },
                    _ => None,
                };
                let Some(base_node) = program.as_ref().nodes.get(base_idx) else {
                    return Self::Deferred;
                };
                if !matches!(
                    base_node.call,
                    crate::operator_catalog::types::OperatorCall::Base(_)
                ) || base_node.fault.is_some()
                    || base_node.lifetime != StepScope::PerFile
                {
                    return Self::Deferred;
                }
                let ([BoundSource::Tree { form, columns, .. }], [Producer::Relation(relation)]) =
                    (base_node.sources.as_slice(), base_node.producers.as_slice())
                else {
                    return Self::Deferred;
                };
                Self::Resolved(ResolvedTreeSource {
                    relation: *relation,
                    form: *form,
                    columns,
                    cached,
                })
            }
            _ => Self::Deferred,
        }
    }
}

/// Retain the selected file projection service and worker recorder.
#[derive(Clone)]
pub(super) struct NativeKeyedService<Policy, Run = ()> {
    /// Borrow the observer and materializer as one configured unit.
    policy: Policy,
    /// Exclusive evaluation loan, present only during a read.
    run: Run,
}
impl<I: Instruments, T: NativeTablesServicePort> NativeKeyedService<NativeReadPolicy<I, T>> {
    /// Preserve caller selection across probes.
    pub(super) const fn new(instruments: I, tables: T) -> Self {
        Self {
            policy: NativeReadPolicy {
                instruments,
                tables,
            },
            run: (),
        }
    }
}
impl<I, T: NativeTablesServicePort> AsRef<T> for NativeKeyedService<NativeReadPolicy<I, T>> {
    fn as_ref(&self) -> &T {
        &self.policy.tables
    }
}
impl<I: Instruments, T: NativeTablesServicePort> NativeKeyedServicePort
    for NativeKeyedService<NativeReadPolicy<I, T>>
{
    type Kit = I;
    fn observer(&self) -> &I {
        &self.policy.instruments
    }
    type Probe<'a, 'p, D, S, P, R>
        = NativeKeyedService<NativeReadPolicy<&'a I, &'a T>, &'a mut Evaluation<'p, D, S, P, R>>
    where
        Self: 'a,
        'p: 'a,
        D: 'p,
        S: Tables + 'p,
        P: PlanInputsServicePort<S> + 'p,
        R: FileResourcesServicePort + 'p;
    type PartnerProbe<'a, 'p, 'd, D, S, P, R>
        = NativeKeyedService<
        NativeReadPolicy<&'a I, &'a T>,
        (&'a mut Evaluation<'p, D, S, P, R>, &'a S::Reader<'d>),
    >
    where
        Self: 'a,
        'p: 'a,
        'd: 'a,
        D: 'p,
        S: Tables + 'p + 'd,
        P: PlanInputsServicePort<S> + 'p,
        R: FileResourcesServicePort + 'p;
}
impl<
    'a,
    'p,
    I: Instruments,
    W: NativeKeyedServicePort<Kit = I> + AsRef<T>,
    T: NativeTablesServicePort,
    D,
    S: Tables,
    P,
    R,
> From<(&'a W, &'a mut Evaluation<'p, D, S, P, R>)>
    for NativeKeyedService<NativeReadPolicy<&'a I, &'a T>, &'a mut Evaluation<'p, D, S, P, R>>
{
    fn from((owner, run): (&'a W, &'a mut Evaluation<'p, D, S, P, R>)) -> Self {
        Self {
            policy: NativeReadPolicy {
                instruments: owner.observer(),
                tables: owner.as_ref(),
            },
            run,
        }
    }
}
impl<
    'a,
    'p,
    'd,
    I: Instruments,
    W: NativeKeyedServicePort<Kit = I> + AsRef<T>,
    T: NativeTablesServicePort,
    D,
    S: Tables + 'd,
    P,
    R,
> From<(&'a W, &'a mut Evaluation<'p, D, S, P, R>, &'a S::Reader<'d>)>
    for NativeKeyedService<
        NativeReadPolicy<&'a I, &'a T>,
        (&'a mut Evaluation<'p, D, S, P, R>, &'a S::Reader<'d>),
    >
{
    fn from(
        (owner, run, driving): (&'a W, &'a mut Evaluation<'p, D, S, P, R>, &'a S::Reader<'d>),
    ) -> Self {
        Self {
            policy: NativeReadPolicy {
                instruments: owner.observer(),
                tables: owner.as_ref(),
            },
            run: (run, driving),
        }
    }
}
impl<I: Instruments, T, D, S, P, R>
    NativeKeyedService<NativeReadPolicy<&I, &T>, (&mut Evaluation<'_, D, S, P, R>, &S::Reader<'_>)>
where
    S: Tables,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
    T: NativeTablesServicePort,
{
    /// Collect each matching native row once, preserving projection order.
    fn positions(
        &self,
        probe: &Probe,
        file: CellWord,
        limit: Count,
    ) -> Result<Vec<Position>, OperatorFault> {
        let (run, driver) = &self.run;
        let inputs = &*run.inputs;
        let tree = inputs.tree();
        let visible = |position: Position| {
            usize::try_from(u32::from(position))
                .is_ok_and(|ordinal| ordinal < usize::from(limit))
                .then_some(position)
        };
        if let Probe::Element(column) = *probe {
            let keys = driver.column(column);
            let mut ordered = Vec::with_capacity(usize::from(driver.rows()));
            for row in RowNumbers::try_from(driver.rows())? {
                if let Ok(id) = u32::try_from(u64::from(keys.at(row)))
                    && let Some(ordinal) = visible(id.into())
                {
                    ordered.push(ordinal);
                }
            }
            ordered.sort_unstable();
            ordered.dedup();
            return Ok(ordered);
        }
        let mut matched = FxHashSet::default();
        let mut visited = FxHashSet::default();
        let (key, file_column) = match *probe {
            Probe::Parent(column) | Probe::Element(column) => (column, None),
            Probe::Span {
                span,
                file: required,
            } => (span, required),
        };
        let keys = driver.column(key);
        let files = file_column.map(|column| driver.column(column));
        for row in RowNumbers::try_from(driver.rows())? {
            match *probe {
                Probe::Element(_) | Probe::Parent(_) => {
                    let Ok(id) = u32::try_from(u64::from(keys.at(row))) else {
                        continue;
                    };
                    let Some(_ordinal) = visible(id.into()) else {
                        continue;
                    };
                    if visited.insert(u64::from(id)) {
                        matched.extend(
                            inputs
                                .tree_reader()
                                .child_rows(tree, id.into())
                                .filter_map(visible),
                        );
                    }
                }
                Probe::Span { .. } => {
                    if files.as_ref().is_some_and(|cursor| cursor.at(row) != file) {
                        continue;
                    }
                    let encoded = u64::from(keys.at(row));
                    if !visited.insert(encoded) {
                        continue;
                    }
                    let start = u32::try_from(encoded >> 32_u32)
                        .map_err(|_overflow| OperatorFault::InvalidSpan)?;
                    let end = u32::try_from(encoded & u64::from(u32::MAX))
                        .map_err(|_overflow| OperatorFault::InvalidSpan)?;
                    matched.extend(
                        inputs
                            .tree_reader()
                            .starting_at(tree, start.into())
                            .filter_map(|pos| {
                                visible(pos).filter(|_| {
                                    u32::from(Element::from((tree, pos)).span.end) == end
                                })
                            }),
                    );
                }
            }
        }
        let mut ordered = matched.into_iter().collect::<Vec<_>>();
        ordered.sort_unstable();
        Ok(ordered)
    }
}

impl<I, T, D, S, P, R> NativeKeyedService<NativeReadPolicy<&I, &T>, &mut Evaluation<'_, D, S, P, R>>
where
    I: Instruments,
    S: Tables,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
    T: NativeTablesServicePort,
{
    /// Read a literal index and hold its table for the lifetime of the caller's slot.
    fn read_bucket<'t>(
        self,
        ordinal: SourceOrdinal,
        condition: BoundCondition<'_>,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<BucketedScan<S::Reader<'t>>, OperatorFault>
    where
        S: 't,
    {
        if let Some(plan) = condition.plan
            && (plan.fallibility == Fallibility::Fallible || plan.bucket_constraints.is_empty())
        {
            return Ok(BucketedScan::Declined);
        }
        let run = self.run;
        let Some(node) = run
            .program
            .as_ref()
            .nodes
            .get(NodeAddress::from(run.node).0)
        else {
            return Err(OperatorFault::NotRun);
        };
        let RunPhase::File(file) = run.inputs.phase() else {
            return Ok(BucketedScan::Declined);
        };
        let TreeSource::Resolved(resolved) =
            TreeSource::from((run.program, &run.buffers.scratch, node, ordinal))
        else {
            return Ok(BucketedScan::Declined);
        };
        let extent = run.inputs.native_extent(resolved.relation);
        if !matches!(extent, NativeExtent::Own | NativeExtent::Whole) {
            return Ok(BucketedScan::Declined);
        }
        let Some(shape) = node.source_shapes.get(usize::from(ordinal)) else {
            return Err(OperatorFault::ShapeMismatch);
        };
        let precomputed_required = if let Some(plan) = condition.plan {
            let Some(logical_col) =
                logical_bucket_column(resolved.form, resolved.columns, shape.as_ref().len())
            else {
                return Ok(BucketedScan::Declined);
            };
            let Some(words) = plan_bucket_words(plan, ordinal, logical_col) else {
                return Ok(BucketedScan::Declined);
            };
            Some(words)
        } else {
            None
        };
        let max_bucket_rows = resolved.cached.map_or(BucketBudget::Unbounded, |table| {
            BucketBudget::Below(Count::from(
                usize::from(run.buffers.store.read(table).rows()) / 4,
            ))
        });
        let used_columns = condition
            .plan
            .and_then(|plan| plan.used_columns.get(usize::from(ordinal)).copied())
            .unwrap_or(ColumnMask::ALL);
        let projection = NativeProjection {
            writer: WriterSlot::Source,
            shape,
            form: resolved.form,
            columns: resolved.columns,
            used_columns,
        };
        let BucketedTable { table, column } = match T::Rows::from((
            self.policy.tables,
            FrameLoan(&mut *run.buffers),
            &*run.inputs,
            &mut *run.resources,
        ))
        .materialize_bucket(BucketScan {
            projection,
            extent,
            file,
            source_ordinal: ordinal,
            condition: condition.scalar,
            precomputed_required,
            max_bucket_rows,
        })? {
            BucketMaterialize::Matched(bucketed) => bucketed,
            BucketMaterialize::Empty => {
                return Ok(BucketedScan::Empty);
            }
            BucketMaterialize::Declined => {
                return Ok(BucketedScan::Declined);
            }
        };
        let reader = run.buffers.store.read_held(slot, table)?;
        run.rows_in = InputCount::from((run.rows_in, reader.rows())).0;
        Ok(BucketedScan::Matched(BucketedReader { reader, column }))
    }
}

/// Native tree key lookup strategy selected for one column of a `TreeSource`.
#[derive(Clone, Copy)]
enum KeyProbeMode {
    /// Direct element ID (`Elements.id`, `Places.id`, or `Edges.child`).
    Element,
    /// All child rows of a parent ID (`Edges.parent`).
    Parent,
    /// Exact encoded byte span (`Elements.span` or `Places.span`).
    Span,
}

/// Collect sorted unique visible tree positions matching `keys` under `mode`.
fn collect_key_positions<S, P>(
    inputs: &P,
    mode: KeyProbeMode,
    limit: Count,
    keys: S::DistinctKeys,
) -> Result<Vec<Position>, OperatorFault>
where
    S: Tables,
    P: PlanInputsServicePort<S>,
{
    let tree = inputs.tree();
    let limit_usize = usize::from(limit);
    let visible = |position: Position| {
        usize::try_from(u32::from(position))
            .is_ok_and(|ord| ord < limit_usize)
            .then_some(position)
    };
    let mut ordered = Vec::with_capacity(keys.len());
    match mode {
        KeyProbeMode::Element => {
            for word in keys {
                if let Ok(id) = u32::try_from(u64::from(word))
                    && let Some(pos) = visible(id.into())
                {
                    ordered.push(pos);
                }
            }
        }
        KeyProbeMode::Parent => {
            for word in keys {
                if let Ok(id) = u32::try_from(u64::from(word))
                    && visible(id.into()).is_some()
                {
                    ordered.extend(
                        inputs
                            .tree_reader()
                            .child_rows(tree, id.into())
                            .filter_map(visible),
                    );
                }
            }
        }
        KeyProbeMode::Span => {
            for word in keys {
                let encoded = u64::from(word);
                if encoded == u64::MAX {
                    continue;
                }
                let start = u32::try_from(encoded >> 32_u32)
                    .map_err(|_overflow| OperatorFault::InvalidSpan)?;
                let end = u32::try_from(encoded & u64::from(u32::MAX))
                    .map_err(|_overflow| OperatorFault::InvalidSpan)?;
                ordered.extend(
                    inputs
                        .tree_reader()
                        .starting_at(tree, start.into())
                        .filter_map(|pos| {
                            visible(pos)
                                .filter(|_| u32::from(Element::from((tree, pos)).span.end) == end)
                        }),
                );
            }
        }
    }
    ordered.sort_unstable();
    ordered.dedup();
    Ok(ordered)
}

impl<I, T, D, S, P, R> NativeProbeServicePort<S>
    for NativeKeyedService<NativeReadPolicy<&I, &T>, &mut Evaluation<'_, D, S, P, R>>
where
    I: Instruments,
    S: Tables,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
    T: NativeTablesServicePort,
{
    fn select_bucket<'t>(
        self,
        ordinal: SourceOrdinal,
        condition: BoundCondition<'_>,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<BucketedScan<S::Reader<'t>>, OperatorFault>
    where
        S: 't,
    {
        let kit = self.policy.instruments;
        let point = concat!(module_path!(), stringify!(::select_bucket)).into();
        let start = kit.enter(point);
        let answer = self.read_bucket(ordinal, condition, slot);
        let outcome = match &answer {
            Ok(BucketedScan::Matched(_)) => stringify!(Matched),
            Ok(BucketedScan::Empty) => stringify!(Empty),
            Ok(BucketedScan::Declined) => stringify!(Declined),
            Err(_fault) => stringify!(Failed),
        };
        kit.outcome(point, outcome.into());
        kit.leave(start, &[]);
        answer
    }

    fn project_keys(
        self,
        target: PlanNodeId,
        ordinal: SourceOrdinal,
        column: ColumnNumber,
        keys: S::DistinctKeys,
    ) -> Result<KeyProbeResult<S::Table, S::DistinctKeys>, OperatorFault> {
        let run = self.run;
        let Some(node) = run.program.as_ref().nodes.get(NodeAddress::from(target).0) else {
            return Err(OperatorFault::NotRun);
        };
        let RunPhase::File(file) = run.inputs.phase() else {
            return Ok(KeyProbeResult::Declined(keys));
        };
        let TreeSource::Resolved(resolved) =
            TreeSource::from((run.program, &run.buffers.scratch, node, ordinal))
        else {
            return Ok(KeyProbeResult::Declined(keys));
        };
        if resolved.cached.is_some_and(|table| {
            keys.len().saturating_mul(4) >= usize::from(run.buffers.store.read(table).rows())
        }) {
            return Ok(KeyProbeResult::Declined(keys));
        }
        let Some(shape) = node.source_shapes.get(usize::from(ordinal)) else {
            return Err(OperatorFault::ShapeMismatch);
        };
        let Ok(col_idx) = usize::try_from(u32::from(column)) else {
            return Ok(KeyProbeResult::Declined(keys));
        };
        let Some(field) = shape.as_ref().get(col_idx) else {
            return Err(OperatorFault::ShapeMismatch);
        };
        let physical = if resolved.columns.is_empty() {
            column
        } else {
            let Some(&mapped) = resolved.columns.get(col_idx) else {
                return Ok(KeyProbeResult::Declined(keys));
            };
            mapped
        };
        let key_mode = match (resolved.form, u32::from(physical), field.kind) {
            (TreeForm::Elements | TreeForm::Places, 0, CellKind::Node)
            | (TreeForm::Edges, 1, CellKind::Node) => KeyProbeMode::Element,
            (TreeForm::Edges, 0, CellKind::Node) => KeyProbeMode::Parent,
            (TreeForm::Elements, 4, CellKind::Span) | (TreeForm::Places, 2, CellKind::Span) => {
                KeyProbeMode::Span
            }
            _ => return Ok(KeyProbeResult::Declined(keys)),
        };
        let tree = run.inputs.tree();
        let extent = run.inputs.native_extent(resolved.relation);
        let limit = match extent {
            NativeExtent::Own => usize::try_from(u32::from(FileSummary::from(tree).own_end))
                .map(Count::from)
                .map_err(|_overflow| OperatorFault::ShapeMismatch)?,
            NativeExtent::Whole => FileSummary::from(tree).elements,
            NativeExtent::Filled => return Ok(KeyProbeResult::Declined(keys)),
        };
        let ordered = collect_key_positions::<S, P>(&*run.inputs, key_mode, limit, keys)?;
        let projection = NativeProjection {
            writer: WriterSlot::Source,
            shape,
            form: resolved.form,
            columns: resolved.columns,
            used_columns: ColumnMask::ALL,
        };
        if ordered.is_empty() {
            T::Rows::from((
                self.policy.tables,
                FrameLoan(&mut *run.buffers),
                &*run.inputs,
                &mut *run.resources,
            ))
            .validate_empty(projection, extent)?;
            return Ok(KeyProbeResult::Empty);
        }
        let table = T::Rows::from((
            self.policy.tables,
            FrameLoan(&mut *run.buffers),
            &*run.inputs,
            &mut *run.resources,
        ))
        .project(projection, extent, file, &ordered)?;
        if usize::from(run.buffers.store.read(&table).rows()) == 0 {
            run.buffers.store.release(table);
            return Ok(KeyProbeResult::Empty);
        }
        Ok(KeyProbeResult::Matched(table))
    }
}

impl<I, T, D, S, P, R> NativePartnerProbeServicePort<S>
    for NativeKeyedService<
        NativeReadPolicy<&I, &T>,
        (&mut Evaluation<'_, D, S, P, R>, &S::Reader<'_>),
    >
where
    I: Instruments,
    T: NativeTablesServicePort,
    S: Tables,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    fn partner<'t>(
        self,
        condition: BoundCondition<'_>,
        partner: SourceOrdinal,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<NativePartner<S::Reader<'t>>, OperatorFault>
    where
        S: 't,
    {
        if let Some(plan) = condition.plan
            && (plan.fallibility == Fallibility::Fallible || plan.cross_equalities.is_empty())
        {
            return Ok(NativePartner::Declined);
        }
        let frame = &*self.run.0;
        let driving = self.run.1;
        let Some(node) = frame.program.as_ref().nodes.get(
            usize::try_from(u32::from(frame.node)).map_err(|_overflow| OperatorFault::NotRun)?,
        ) else {
            return Err(OperatorFault::NotRun);
        };
        let RunPhase::File(file) = frame.inputs.phase() else {
            return Ok(NativePartner::Declined);
        };
        let TreeSource::Resolved(resolved) =
            TreeSource::from((frame.program, &frame.buffers.scratch, node, partner))
        else {
            return Ok(NativePartner::Declined);
        };
        if resolved.cached.is_some_and(|table| {
            usize::from(driving.rows()).saturating_mul(4)
                >= usize::from(frame.buffers.store.read(table).rows())
        }) {
            return Ok(NativePartner::Declined);
        }
        let ResolvedTreeSource {
            relation,
            form,
            columns,
            ..
        } = resolved;
        let key = if let Some(plan) = condition.plan {
            let Some(found) = probe_from_equalities(form, &plan.cross_equalities, partner, columns)
            else {
                return Ok(NativePartner::Declined);
            };
            found
        } else {
            let Some(found) =
                Option::<Probe>::from(ProbeQuery(form, condition.scalar, partner, columns))
            else {
                return Ok(NativePartner::Declined);
            };
            found
        };
        let Some(shape) = node.source_shapes.get(usize::from(partner)) else {
            return Err(OperatorFault::ShapeMismatch);
        };
        let tree = frame.inputs.tree();
        let extent = frame.inputs.native_extent(relation);
        let limit = match extent {
            NativeExtent::Own => usize::try_from(u32::from(FileSummary::from(tree).own_end))
                .map(Count::from)
                .map_err(|_overflow| OperatorFault::ShapeMismatch)?,
            NativeExtent::Whole => FileSummary::from(tree).elements,
            NativeExtent::Filled => return Ok(NativePartner::Declined),
        };
        let matched = self.positions(&key, file, limit)?;
        let run = self.run.0;
        let used_columns = condition
            .plan
            .and_then(|plan| plan.used_columns.get(usize::from(partner)).copied())
            .unwrap_or(ColumnMask::ALL);
        let projection = NativeProjection {
            writer: WriterSlot::Source,
            shape,
            form,
            columns,
            used_columns,
        };
        if matched.is_empty() {
            T::Rows::from((
                self.policy.tables,
                FrameLoan(&mut *run.buffers),
                &*run.inputs,
                &mut *run.resources,
            ))
            .validate_empty(projection, extent)?;
            return Ok(NativePartner::Empty);
        }
        let result = T::Rows::from((
            self.policy.tables,
            FrameLoan(&mut *run.buffers),
            &*run.inputs,
            &mut *run.resources,
        ))
        .project(projection, extent, file, &matched)?;
        let reader = run.buffers.store.read_held(slot, result)?;
        run.rows_in = InputCount::from((run.rows_in, reader.rows())).0;
        Ok(NativePartner::Matched(reader))
    }
}
