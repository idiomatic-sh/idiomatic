//! Resolve native tree join keys against the driver's borrowed columns, then project matching tree rows in element order.
use crate::compare::types::Comparator;
use crate::compare::types::Scalar;
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::Producer;
use crate::prepare::types::{BoundSource, TreeForm};
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::types::{NativeExtent, RunPhase};

use ryo_table::{
    CellWord, ColumnNumber, ColumnRead as _, Position, StoredRead as _, TableColumns, Tables,
};
use ryo_tree::TreeRead as _;

/// An equality between one driver column and a projected native column.
#[derive(Clone, Copy)]
struct JoinedColumn {
    /// Column read from each row of the driving table.
    driver: ColumnNumber,
    /// Ordinal in the original native relation.
    native: ColumnNumber,
    /// Shared cell kind of both columns.
    kind: ryo_table::CellKind,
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
    use crate::operator_catalog::concepts::select_execution::service::{
        Fallibility, flatten_conjuncts, has_fallible,
    };
    use ryo_table::CellKind;
    if has_fallible(condition) == Fallibility::Fallible {
        return None;
    }
    let mut conjuncts = Vec::new();
    flatten_conjuncts(condition, &mut conjuncts);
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
    inputs: &impl PlanInputs<S>,
    file: CellWord,
    limit: ryo_table::Count,
) -> Result<Vec<Position>, OperatorFault>
where
    S: Tables,
{
    let tree = inputs.tree();
    let mut matched = rustc_hash::FxHashSet::default();
    let mut visited = rustc_hash::FxHashSet::default();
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
                    matched.extend(tree.child_rows(id.into()).filter_map(visible));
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
                matched.extend(tree.starting_at(start.into()).filter_map(|pos| {
                    visible(pos).filter(|_| u32::from(tree.span_of(pos).end) == end)
                }));
            }
        }
    }
    let mut ordered = matched.into_iter().collect::<Vec<_>>();
    ordered.sort_unstable();
    Ok(ordered)
}

/// Decline any source, phase or key shape without a matching native query; the caller reads its usual table.
pub(crate) fn partner<'t, D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    condition: &Scalar,
    partner: SourceOrdinal,
    driving: &impl TableColumns,
    slot: &'t std::cell::OnceCell<S::Table>,
) -> Result<Option<S::Reader<'t>>, OperatorFault>
where
    S: Tables + 't,
    P: PlanInputs<S>,
    R: Resources,
{
    let node = run
        .program
        .as_ref()
        .nodes
        .get(usize::try_from(u32::from(run.node)).map_err(|_overflow| OperatorFault::NotRun)?)
        .ok_or(OperatorFault::NotRun)?;
    let (
        Some(BoundSource::Tree { form, columns, .. }),
        Some(Producer::Relation(relation)),
        RunPhase::File(file),
    ) = (
        node.sources.get(usize::from(partner)),
        node.producers.get(usize::from(partner)),
        run.inputs.phase(),
    )
    else {
        return Ok(None);
    };
    let Some(key) = lookup(*form, condition, partner, columns) else {
        return Ok(None);
    };
    let shape = node
        .source_shapes
        .get(usize::from(partner))
        .ok_or(OperatorFault::ShapeMismatch)?;
    // Text projection can intern new spellings in file order; decline keyed reads for `text`.
    // Kind and field words belong to fixed grammar vocabularies, so keyed projection is safe
    // once all present grammar kind codes are validated in-bounds.
    let width = ryo_table::table::service::columns(shape).len();
    let projects = |physical: ColumnNumber| {
        if columns.is_empty() {
            usize::try_from(u32::from(physical)).is_ok_and(|index| index < width)
        } else {
            columns.contains(&physical)
        }
    };
    if *form == TreeForm::Elements && projects(2.into()) {
        return Ok(None);
    }
    let tree = run.inputs.tree();
    if *form == TreeForm::Elements
        && projects(1.into())
        && ryo_tree::tree_read::service::kinds(tree.kinds_present())
            .any(|code| usize::from(u16::from(code)) >= run.inputs.kind_words().len())
    {
        return Err(OperatorFault::Unbound);
    }
    let limit = match run.inputs.native_extent(*relation) {
        NativeExtent::Own => usize::try_from(u32::from(tree.own_end()))
            .map(ryo_table::Count::from)
            .map_err(|_overflow| OperatorFault::ShapeMismatch)?,
        NativeExtent::Whole => tree.element_count(),
        NativeExtent::Filled => return Ok(None),
    };
    let matched = positions(&key, driving, run.inputs, file, limit)?;
    let result = crate::run::concepts::native_tables::service::project(
        run.buffers,
        run.inputs,
        run.resources,
        crate::run::concepts::native_tables::service::Projection {
            writer: crate::run::types::WriterSlot::Source(crate::run::types::SourceSlot {
                node: run.node,
                input: partner,
            }),
            shape,
            form: *form,
            columns,
        },
        file,
        matched.into_iter().map(Ok),
    )?;
    let reader = crate::run::concepts::inputs::service::read_held(
        &run.buffers.as_ref().store,
        slot,
        result,
    )?;
    crate::run::concepts::inputs::service::count_input(&mut run.rows_in, reader.rows());
    Ok(Some(reader))
}

/// Read a single select source directly via native `ids_of_kind`/`ids_of_field` buckets when eligible.
pub(crate) fn select_bucket<'t, D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    ordinal: SourceOrdinal,
    condition: &Scalar,
    slot: &'t std::cell::OnceCell<S::Table>,
) -> Result<Option<S::Reader<'t>>, OperatorFault>
where
    S: Tables + 't,
    P: PlanInputs<S>,
    R: Resources,
{
    let node = run
        .program
        .as_ref()
        .nodes
        .get(crate::prepare::concepts::demands::service::plan_index(run.node).0)
        .ok_or(OperatorFault::NotRun)?;
    let (
        Some(BoundSource::Tree { form, columns, .. }),
        Some(Producer::Relation(relation)),
        RunPhase::File(file),
    ) = (
        node.sources.get(usize::from(ordinal)),
        node.producers.get(usize::from(ordinal)),
        run.inputs.phase(),
    )
    else {
        return Ok(None);
    };
    let extent = run.inputs.native_extent(*relation);
    if !matches!(extent, NativeExtent::Own | NativeExtent::Whole) {
        return Ok(None);
    }
    let shape = node
        .source_shapes
        .get(usize::from(ordinal))
        .ok_or(OperatorFault::ShapeMismatch)?;
    let Some(table) = crate::run::concepts::native_tables::service::materialize_bucket(
        run.buffers,
        run.inputs,
        run.resources,
        crate::run::concepts::native_tables::service::BucketScan {
            projection: crate::run::concepts::native_tables::service::Projection {
                writer: crate::run::types::WriterSlot::Source(crate::run::types::SourceSlot {
                    node: run.node,
                    input: ordinal,
                }),
                shape,
                form: *form,
                columns,
            },
            extent,
            file,
            source_ordinal: ordinal,
            condition,
        },
    )?
    else {
        return Ok(None);
    };
    let reader =
        crate::run::concepts::inputs::service::read_held(&run.buffers.as_ref().store, slot, table)?;
    crate::run::concepts::inputs::service::count_input(&mut run.rows_in, reader.rows());
    Ok(Some(reader))
}
