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

/// Choose a native read when every operand identifies one of the supported keys.
pub(crate) fn lookup(
    form: TreeForm,
    condition: &Scalar,
    partner: SourceOrdinal,
    projection: &[ColumnNumber],
) -> Option<Probe> {
    if let Scalar::And(first, second) = condition {
        let first_key = column(first, partner, projection)?;
        let second_key = column(second, partner, projection)?;
        return match (
            form,
            u32::from(first_key.native),
            u32::from(second_key.native),
        ) {
            (TreeForm::Elements, 3, 4) => Some(Probe::Span {
                span: second_key.driver,
                file: Some(first_key.driver),
            }),
            (TreeForm::Elements, 4, 3) => Some(Probe::Span {
                span: first_key.driver,
                file: Some(second_key.driver),
            }),
            _ => None,
        };
    }
    let key = column(condition, partner, projection)?;
    match (form, u32::from(key.native)) {
        (TreeForm::Elements, 0) | (TreeForm::Edges, 1) => Some(Probe::Element(key.driver)),
        (TreeForm::Edges, 0) => Some(Probe::Parent(key.driver)),
        (TreeForm::Elements, 4) => Some(Probe::Span {
            span: key.driver,
            file: None,
        }),
        _ => None,
    }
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
    // Kind lookup can refuse an unbound grammar code. Text and edge-field projections
    // can intern a new spelling; preserve their original file-order evaluation.
    let width = ryo_table::table::service::columns(shape).len();
    let projects = |physical: ColumnNumber| {
        if columns.is_empty() {
            usize::try_from(u32::from(physical)).is_ok_and(|index| index < width)
        } else {
            columns.contains(&physical)
        }
    };
    if match form {
        TreeForm::Elements => projects(1.into()) || projects(2.into()),
        TreeForm::Edges => projects(3.into()),
        TreeForm::Places | TreeForm::TokenLinks => false,
    } {
        return Ok(None);
    }
    let tree = run.inputs.tree();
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
