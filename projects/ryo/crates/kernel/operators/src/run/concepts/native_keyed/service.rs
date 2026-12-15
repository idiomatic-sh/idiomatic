//! Resolve native tree join keys against the driver's borrowed columns, then project matching tree rows in element order.
use super::interface::NativeKeyedServicePort;
use super::schema::{BucketedReader, BucketedScan};
use crate::compare::types::{Comparator, Scalar};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::types::BoundCondition;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::concepts::predicate_terms::interface::PredicateTermsServicePort as _;
use crate::operator_catalog::concepts::select_execution::schema::Fallibility;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{
    BoundNode, BoundSource, PreparedProgram, Producer, StepScope, TreeForm,
};
use crate::run::concepts::native_tables::schema::Projection;
use crate::run::concepts::native_tables::service::{BucketMaterialize, BucketScan, BucketedTable};
use crate::run::types::{FileBuffers, NativeExtent, NodeTable, RunPhase, WriterSlot};
use crate::steps::types::{RelationInput, SourceOrdinal};
use instrumentation::Instruments;
use rustc_hash::FxHashSet;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count, Position};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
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
pub(crate) fn lookup(
    form: TreeForm,
    condition: &Scalar,
    partner: SourceOrdinal,
    projection: &[ColumnNumber],
) -> Option<Probe> {
    if condition.has_fallible() == Fallibility::Fallible {
        return None;
    }
    let mut conjuncts = Vec::new();
    condition.flatten_conjuncts(&mut conjuncts);
    let mut element = None;
    let mut parent = None;
    let mut span = None;
    let mut file = None;
    for conjunct in conjuncts {
        let Some(key) = column(conjunct, partner, projection) else {
            continue;
        };
        match (form, u32::from(key.native), key.kind) {
            (TreeForm::Elements, 0, CellKind::Node) | (TreeForm::Edges, 1, CellKind::Node)
                if element.is_none() =>
            {
                element = Some(key.driver);
            }
            (TreeForm::Edges, 0, CellKind::Node) if parent.is_none() => {
                parent = Some(key.driver);
            }
            (TreeForm::Elements, 4, CellKind::Span) if span.is_none() => {
                span = Some(key.driver);
            }
            (TreeForm::Elements, 3, CellKind::File) if file.is_none() => {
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

/// Produce the union of matching right rows once. The standard select still consumes each left
/// occurrence, applies its predicate and projects in its normal order.
fn positions<S>(
    probe: &Probe,
    driver: &impl TableColumns,
    inputs: &impl PlanInputsServicePort<S>,
    file: CellWord,
    limit: Count,
) -> Result<Vec<Position>, OperatorFault>
where
    S: Tables,
{
    let tree = inputs.tree();
    let mut matched = FxHashSet::default();
    let mut visited = FxHashSet::default();
    let visible = |position: Position| {
        usize::try_from(u32::from(position))
            .is_ok_and(|ordinal| ordinal < usize::from(limit))
            .then_some(position)
    };
    let (key, file_column) = match *probe {
        Probe::Parent(column) | Probe::Element(column) => (column, None),
        Probe::Span {
            span,
            file: required,
        } => (span, required),
    };
    let keys = driver.column(key);
    let files = file_column.map(|column| driver.column(column));
    for row in crate::operator_catalog::concepts::columns::service::row_numbers(driver.rows())? {
        match *probe {
            Probe::Element(_) | Probe::Parent(_) => {
                let Ok(id) = u32::try_from(u64::from(keys.at(row))) else {
                    continue;
                };
                let Some(ordinal) = visible(id.into()) else {
                    continue;
                };
                if matches!(probe, Probe::Element(_)) {
                    let _inserted = matched.insert(ordinal);
                    continue;
                }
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
                            visible(pos)
                                .filter(|_| u32::from(Element::from((tree, pos)).span.end) == end)
                        }),
                );
            }
        }
    }
    let mut ordered = matched.into_iter().collect::<Vec<_>>();
    ordered.sort_unstable();
    Ok(ordered)
}

/// Resolved native tree source backing either a direct `Tree` input or a single-hop `Base(Tree)`.
#[derive(Clone, Copy)]
pub(crate) struct ResolvedTreeSource<'p> {
    /// Underlying relation identifier for `native_extent`.
    pub relation: RelationInput,
    /// Native tree traversal form.
    pub form: TreeForm,
    /// Physical column ordinals in projection order (empty means implicit leading columns).
    pub columns: &'p [ColumnNumber],
}

/// Internal tree resolution paired with the upstream `Base` node's materialized row count, if any.
#[derive(Clone, Copy)]
struct ResolvedWithBudget<'p> {
    /// Underlying tree projection metadata.
    source: ResolvedTreeSource<'p>,
    /// Row count of an upstream `Base` node when it is already materialized in the per-file frame.
    materialized_rows: Option<Count>,
}

/// Resolve either a direct `(BoundSource::Tree, Producer::Relation)` input or a single-hop
/// `OperatorCall::Base` node wrapping a per-file `Tree` input, including materialized row count.
fn resolve_tree_with_budget<'p, S>(
    program: &'p PreparedProgram,
    buffers: &FileBuffers<S>,
    node: &'p BoundNode,
    ordinal: SourceOrdinal,
) -> Option<ResolvedWithBudget<'p>>
where
    S: Tables,
{
    let idx = usize::from(ordinal);
    match (node.sources.get(idx), node.producers.get(idx)) {
        (Some(BoundSource::Tree { form, columns, .. }), Some(Producer::Relation(relation))) => {
            Some(ResolvedWithBudget {
                source: ResolvedTreeSource {
                    relation: *relation,
                    form: *form,
                    columns,
                },
                materialized_rows: None,
            })
        }
        (Some(BoundSource::Node(base_id)), Some(Producer::Node(prod_id))) if base_id == prod_id => {
            let base_idx = crate::prepare::concepts::demands::service::plan_index(*base_id).0;
            if matches!(
                buffers.scratch.constants.get(base_id),
                Some(NodeTable::Materialized(_) | NodeTable::Empty)
            ) {
                return None;
            }
            let slot_idx = usize::try_from(
                crate::run::concepts::inputs::service::frame_slot_of(
                    &buffers.scratch.coloring,
                    &buffers.scratch.protected,
                    *base_id,
                )
                .0,
            )
            .unwrap_or(usize::MAX);
            let materialized_rows = match buffers.scratch.frame.get(slot_idx) {
                Some(entry) if entry.owner == *base_id => match &entry.value {
                    NodeTable::Absent => None,
                    NodeTable::Empty => return None,
                    NodeTable::Materialized(handle) => Some(Count::from(usize::from(
                        buffers.store.read(handle.as_ref()).rows(),
                    ))),
                },
                _ => None,
            };
            let base_node = program.as_ref().nodes.get(base_idx)?;
            if !matches!(
                base_node.call,
                crate::operator_catalog::types::OperatorCall::Base(_)
            ) || base_node.fault.is_some()
                || base_node.lifetime != StepScope::PerFile
            {
                return None;
            }
            let ([BoundSource::Tree { form, columns, .. }], [Producer::Relation(relation)]) =
                (base_node.sources.as_slice(), base_node.producers.as_slice())
            else {
                return None;
            };
            Some(ResolvedWithBudget {
                source: ResolvedTreeSource {
                    relation: *relation,
                    form: *form,
                    columns,
                },
                materialized_rows,
            })
        }
        _ => None,
    }
}

/// Resolve either a direct `(BoundSource::Tree, Producer::Relation)` input or a single-hop
/// `OperatorCall::Base` node wrapping a per-file `Tree` input.
/// Never bypasses a seeded cross-file constant or an already-empty `Base` node.
pub(crate) fn resolve_tree_source<'p, S>(
    program: &'p PreparedProgram,
    buffers: &FileBuffers<S>,
    node: &'p BoundNode,
    ordinal: SourceOrdinal,
) -> Option<ResolvedTreeSource<'p>>
where
    S: Tables,
{
    resolve_tree_with_budget(program, buffers, node, ordinal).map(|found| found.source)
}

/// Outcome of probing a native syntax tree partner against driving join keys.
pub(crate) enum NativePartner<'t, S: Tables + 't> {
    /// Non-empty matching partner rows materialized into `slot`.
    Matched(S::Reader<'t>),
    /// Native probe succeeded with zero matching rows (no table allocated).
    Empty,
    /// Native probe declined; caller should read the partner input normally.
    Declined,
}

/// Decline any source, phase or key shape without a matching native query; the caller reads its usual table.
pub(crate) fn partner<'t, D, S, P, R>(
    run: &mut Evaluation<'_, D, S, P, R>,
    condition: &Scalar,
    partner: SourceOrdinal,
    driving: &impl TableColumns,
    slot: &'t OnceCell<S::Table>,
) -> Result<NativePartner<'t, S>, OperatorFault>
where
    S: Tables + 't,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    let Some(node) = run
        .program
        .as_ref()
        .nodes
        .get(usize::try_from(u32::from(run.node)).map_err(|_overflow| OperatorFault::NotRun)?)
    else {
        return Err(OperatorFault::NotRun);
    };
    let RunPhase::File(file) = run.inputs.phase() else {
        return Ok(NativePartner::Declined);
    };
    let Some(resolved) = resolve_tree_with_budget(run.program, run.buffers, node, partner) else {
        return Ok(NativePartner::Declined);
    };
    if resolved
        .materialized_rows
        .is_some_and(|rows| usize::from(driving.rows()).saturating_mul(4) >= usize::from(rows))
    {
        return Ok(NativePartner::Declined);
    }
    let ResolvedTreeSource {
        relation,
        form,
        columns,
    } = resolved.source;
    let Some(key) = lookup(form, condition, partner, columns) else {
        return Ok(NativePartner::Declined);
    };
    let Some(shape) = node.source_shapes.get(usize::from(partner)) else {
        return Err(OperatorFault::ShapeMismatch);
    };
    // Text projection can intern new spellings in file order; decline keyed reads for `text`.
    // Kind and field words belong to fixed grammar vocabularies, so keyed projection is safe
    // once all present grammar kind codes are validated in-bounds.
    let width = shape.as_ref().len();
    let projects = |physical: ColumnNumber| {
        if columns.is_empty() {
            usize::try_from(u32::from(physical)).is_ok_and(|index| index < width)
        } else {
            columns.contains(&physical)
        }
    };
    if form == TreeForm::Elements && projects(2.into()) {
        return Ok(NativePartner::Declined);
    }
    let tree = run.inputs.tree();
    if form == TreeForm::Elements
        && projects(1.into())
        && run
            .inputs
            .tree_reader()
            .kinds(tree)
            .any(|code| usize::from(u16::from(code)) >= run.inputs.kind_words().len())
    {
        return Err(OperatorFault::Unbound);
    }
    let limit = match run.inputs.native_extent(relation) {
        NativeExtent::Own => usize::try_from(u32::from(FileSummary::from(tree).own_end))
            .map(Count::from)
            .map_err(|_overflow| OperatorFault::ShapeMismatch)?,
        NativeExtent::Whole => FileSummary::from(tree).elements,
        NativeExtent::Filled => return Ok(NativePartner::Declined),
    };
    let matched = positions(&key, driving, run.inputs, file, limit)?;
    let projection = Projection {
        writer: WriterSlot::Source,
        shape,
        form,
        columns,
    };
    if matched.is_empty() {
        let _width = crate::run::concepts::native_tables::service::validate_projection(projection)?;
        return Ok(NativePartner::Empty);
    }
    let result = crate::run::concepts::native_tables::service::project(
        run.buffers,
        run.inputs,
        run.resources,
        projection,
        file,
        matched.into_iter().map(Ok),
    )?;
    let reader =
        crate::run::concepts::inputs::service::read_held(&run.buffers.store, slot, result)?;
    crate::run::concepts::inputs::service::count_input(&mut run.rows_in, reader.rows());
    Ok(NativePartner::Matched(reader))
}

/// Probe the selected native index and record its result.
#[derive(Clone)]
pub(super) struct NativeKeyedService<I> {
    /// Observer shared with the execution that opened this service.
    instruments: I,
}
impl<I: Instruments> NativeKeyedService<I> {
    /// Observe native index probes through the current execution.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> NativeKeyedServicePort for NativeKeyedService<I> {
    fn select_bucket<'t, D, S, P, R>(
        &self,
        run: &mut Evaluation<'_, D, S, P, R>,
        ordinal: SourceOrdinal,
        condition: BoundCondition<'_>,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<BucketedScan<S::Reader<'t>>, OperatorFault>
    where
        S: Tables + 't,
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort,
    {
        let kit = &self.instruments;
        let point = concat!(module_path!(), stringify!(::select_bucket)).into();
        let start = kit.enter(point);
        let answer = read_bucket(run, ordinal, condition.0, slot);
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
}

/// Read a single select source directly via native `ids_of_kind`/`ids_of_field` buckets when eligible.
fn read_bucket<'t, D, S, P, R>(
    run: &mut Evaluation<'_, D, S, P, R>,
    ordinal: SourceOrdinal,
    condition: &Scalar,
    slot: &'t OnceCell<S::Table>,
) -> Result<BucketedScan<S::Reader<'t>>, OperatorFault>
where
    S: Tables + 't,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    let Some(node) = run
        .program
        .as_ref()
        .nodes
        .get(crate::prepare::concepts::demands::service::plan_index(run.node).0)
    else {
        return Err(OperatorFault::NotRun);
    };
    let RunPhase::File(file) = run.inputs.phase() else {
        return Ok(BucketedScan::Declined);
    };
    let Some(resolved) = resolve_tree_with_budget(run.program, run.buffers, node, ordinal) else {
        return Ok(BucketedScan::Declined);
    };
    let extent = run.inputs.native_extent(resolved.source.relation);
    if !matches!(extent, NativeExtent::Own | NativeExtent::Whole) {
        return Ok(BucketedScan::Declined);
    }
    let Some(shape) = node.source_shapes.get(usize::from(ordinal)) else {
        return Err(OperatorFault::ShapeMismatch);
    };
    let max_bucket_rows = resolved
        .materialized_rows
        .map(|rows| Count::from(usize::from(rows) / 4));
    let BucketedTable { table, column } =
        match crate::run::concepts::native_tables::service::materialize_bucket(
            run.buffers,
            run.inputs,
            run.resources,
            BucketScan {
                projection: Projection {
                    writer: WriterSlot::Source,
                    shape,
                    form: resolved.source.form,
                    columns: resolved.source.columns,
                },
                extent,
                file,
                source_ordinal: ordinal,
                condition,
                max_bucket_rows,
            },
        )? {
            BucketMaterialize::Matched(bucketed) => bucketed,
            BucketMaterialize::Empty => {
                return Ok(BucketedScan::Empty);
            }
            BucketMaterialize::Declined => {
                return Ok(BucketedScan::Declined);
            }
        };
    let reader = crate::run::concepts::inputs::service::read_held(&run.buffers.store, slot, table)?;
    crate::run::concepts::inputs::service::count_input(&mut run.rows_in, reader.rows());
    Ok(BucketedScan::Matched(BucketedReader { reader, column }))
}
