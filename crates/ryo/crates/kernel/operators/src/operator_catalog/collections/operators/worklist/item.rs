//! Arguments of the worklist operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::prepare::concepts::steps::types::StepNumber;

/// Roots, edges and lattice bounds of a worklist traversal.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorklistArguments {
    /// Input step furnishing the source rows.
    pub from: StepNumber,
    /// Step supplying edge rows.
    pub edges: StepNumber,
    /// Step defining the ordering of states.
    pub lattice: StepNumber,
    /// Column identifying a root vertex.
    pub root: ryo_table::ColumnName,
    /// Column containing the initial state.
    pub state: ryo_table::ColumnName,
    /// Column identifying an edge origin.
    pub source: ryo_table::ColumnName,
    /// Column identifying an edge destination.
    pub destination: ryo_table::ColumnName,
    /// Column specifying transition order.
    pub order: ryo_table::ColumnName,
    /// Edge state before the transition.
    pub before: ryo_table::ColumnName,
    /// Name of the reached state in the emitted transition.
    pub output: ryo_table::ColumnName,
    /// Edge state after the transition.
    pub after: ryo_table::ColumnName,
    /// Lower endpoint of the lattice order.
    pub lower: ryo_table::ColumnName,
    /// Upper endpoint of the lattice order.
    pub upper: ryo_table::ColumnName,
    /// Root columns identifying the traversal partition.
    pub root_keys: Vec<ryo_table::ColumnName>,
    /// Corresponding partition columns on edges.
    pub edge_keys: Vec<ryo_table::ColumnName>,
    /// Steps in the order written by the caller.
    pub written_inputs: StepInputs,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &WorklistArguments) -> StepInputs {
    StepInputs(arguments.written_inputs.0.clone())
}

use crate::operator_catalog::concepts::columns::service::{by_step, field, named, pick};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, Shape};
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(
    arguments: &WorklistArguments,
    shapes: &[&Shape],
) -> Result<Shape, OperatorFault> {
    let source = by_step(&arguments.written_inputs, shapes, arguments.from)?;
    let edges = by_step(&arguments.written_inputs, shapes, arguments.edges)?;
    let lattice = by_step(&arguments.written_inputs, shapes, arguments.lattice)?;
    if arguments.root_keys.len() != arguments.edge_keys.len() {
        return Err(OperatorFault::ShapeMismatch);
    }
    let mut output = pick(source, &arguments.root_keys)?;
    for (key, other) in output.iter().zip(&arguments.edge_keys) {
        if key.kind != named(edges, other)?.kind {
            return Err(OperatorFault::ShapeMismatch);
        }
    }
    let root = named(source, &arguments.root)?.kind;
    let state = named(source, &arguments.state)?.kind;
    for (shape, column, kind) in [
        (edges, &arguments.source, root),
        (edges, &arguments.destination, root),
        (edges, &arguments.order, CellKind::Number),
        (edges, &arguments.before, state),
        (edges, &arguments.after, state),
        (lattice, &arguments.lower, state),
        (lattice, &arguments.upper, state),
    ] {
        if named(shape, column)?.kind != kind {
            return Err(OperatorFault::ShapeMismatch);
        }
    }
    output.extend([
        field(&arguments.root, root),
        field(&arguments.source, root),
        field(&arguments.destination, root),
        field(&arguments.order, CellKind::Number),
        field(&arguments.before, state),
        field(&arguments.output, state),
    ]);
    Ok(output.into())
}

use crate::kernels::concepts::columns::schema::{
    OpenedColumns, bind_columns, open_column, opened_columns, ordinal, row_numbers,
};
use ryo_table::{ColumnNumber, ColumnRead as _, RowNumber, TableColumns, TableWrite};

use crate::operator_catalog::concepts::worklist_lattice::schema::{
    Lattice, StateId, bottom, join_states, read_lattice, state_id, state_word,
};

/// A borrowed input relation together with the schema used to bind its columns.
pub(crate) struct Input<'a, T> {
    /// Borrowed physical relation supplied by the worker.
    pub rows: &'a T,
    /// Logical columns bound at preparation.
    pub shape: &'a Shape,
}

use crate::operator_catalog::concepts::worklist_traversal::schema::{
    Output, Scheduled, Traversal, emit, next, reach, start, state,
};

/// State retained by one worker between graph runs, including its validated transition index.
#[derive(Default, Debug)]
pub(crate) struct WorkQueue {
    /// Reusable order and least upper bounds.
    lattice: Lattice,
    /// Row indices grouped by partition and root.
    roots: Vec<RowNumber>,
    /// Row indices sorted by transition key.
    edges: Vec<RowNumber>,
    /// Partition columns of the root relation.
    root_keys: Vec<ColumnNumber>,
    /// Kinds of the root partitions in written order.
    root_kinds: Vec<CellKind>,
    /// Corresponding partition columns of the edge relation.
    edge_keys: Vec<ColumnNumber>,
    /// Per-root traversal state cleared before each independently seeded walk.
    traversal: Traversal,
}

/// Validate every transition, then order the reusable relation index for lookup.
fn order_edges(
    ordered: &mut Vec<RowNumber>,
    rows: ryo_table::RowCount,
    validate: impl Fn(RowNumber) -> Result<(), OperatorFault>,
    compare: impl Fn(&RowNumber, &RowNumber) -> std::cmp::Ordering,
) -> Result<(), OperatorFault> {
    ordered.clear();
    for row in row_numbers(rows)? {
        validate(row)?;
        ordered.push(row);
    }
    ordered.sort_unstable_by(&compare);
    if ordered
        .windows(2)
        .any(|pair| matches!(pair, [left, right] if compare(left, right).is_eq()))
    {
        return Err(OperatorFault::DuplicateOrder);
    }
    Ok(())
}

/// Bind partition column names once before reading any cells.
fn select_keys(
    target: &mut Vec<ColumnNumber>,
    shape: &Shape,
    names: &[ryo_table::ColumnName],
) -> Result<(), OperatorFault> {
    target.clear();
    for name in names {
        target.push(ordinal(shape, name)?);
    }
    Ok(())
}

/// Sort row ordinals in partition and root order without copying table cells.
fn sort_roots(
    target: &mut Vec<RowNumber>,
    rows: ryo_table::RowCount,
    compare: impl Fn(&RowNumber, &RowNumber) -> std::cmp::Ordering,
) -> Result<(), OperatorFault> {
    target.clear();
    target.extend(row_numbers(rows)?);
    target.sort_unstable_by(compare);
    Ok(())
}

/// An empty lattice supports only an empty traversal.
fn empty_lattice(
    roots: ryo_table::RowCount,
    edges: ryo_table::RowCount,
) -> Result<(), OperatorFault> {
    if usize::from(roots) == 0 && usize::from(edges) == 0 {
        Ok(())
    } else {
        Err(OperatorFault::NotALattice)
    }
}

/// Physical edge columns shared by validation, ordering and traversal.
struct EdgeColumns<C> {
    /// Origin of an edge.
    source: C,
    /// Destination of an edge.
    target: C,
    /// Required input state.
    before: C,
    /// Resulting state.
    after: C,
    /// Signed transition order.
    rank: C,
}

/// Bind the input columns and build the ordered, validated transition index.
fn index_edges<'a, E, C>(
    arguments: &WorklistArguments,
    edges: &'a E,
    edge_shape: &Shape,
    edge_keys: &[impl ryo_table::ColumnRead],
    opened: &mut OpenedColumns<E::Cursor<'a>>,
    lattice: &crate::operator_catalog::concepts::worklist_lattice::schema::Order<'_, C>,
    ordered: &mut Vec<RowNumber>,
) -> Result<EdgeColumns<E::Cursor<'a>>, OperatorFault>
where
    E: TableColumns,
    C: ryo_table::ColumnRead,
{
    let edge_part = |row| edge_keys.iter().map(move |cursor| cursor.at(row));
    let source = open_column(opened, edges, ordinal(edge_shape, &arguments.source)?);
    let target = open_column(opened, edges, ordinal(edge_shape, &arguments.destination)?);
    let before = open_column(opened, edges, ordinal(edge_shape, &arguments.before)?);
    let after = open_column(opened, edges, ordinal(edge_shape, &arguments.after)?);
    let rank = open_column(opened, edges, ordinal(edge_shape, &arguments.order)?);
    order_edges(
        ordered,
        edges.rows(),
        |row| {
            let _: StateId = state_id(lattice, after.at(row))?;
            let _: StateId = state_id(lattice, before.at(row))?;
            Ok(())
        },
        |left, right| {
            edge_part(*left)
                .cmp(edge_part(*right))
                .then_with(|| source.at(*left).cmp(&source.at(*right)))
                .then_with(|| before.at(*left).cmp(&before.at(*right)))
                .then_with(|| {
                    u64::from(rank.at(*left))
                        .cast_signed()
                        .cmp(&u64::from(rank.at(*right)).cast_signed())
                })
        },
    )?;
    Ok(EdgeColumns {
        source,
        target,
        before,
        after,
        rank,
    })
}

/// Execute the monotone worklist in partition, root and signed edge order.
pub(crate) fn run(
    arguments: &WorklistArguments,
    Input {
        rows: roots,
        shape: root_shape,
    }: Input<'_, impl TableColumns>,
    Input {
        rows: edges,
        shape: edge_shape,
    }: Input<'_, impl TableColumns>,
    Input {
        rows: order,
        shape: lattice_shape,
    }: Input<'_, impl TableColumns>,
    output: &mut impl TableWrite,
    scratch: &mut WorkQueue,
) -> Result<(), OperatorFault> {
    let Some(lattice) = read_lattice(
        &mut scratch.lattice,
        order,
        ordinal(lattice_shape, &arguments.lower)?,
        ordinal(lattice_shape, &arguments.upper)?,
    )?
    else {
        return empty_lattice(roots.rows(), edges.rows());
    };
    select_keys(&mut scratch.root_keys, root_shape, &arguments.root_keys)?;
    select_keys(&mut scratch.edge_keys, edge_shape, &arguments.edge_keys)?;
    let (mut root_opened, mut edge_opened) = (opened_columns(), opened_columns());
    let root_fields = bind_columns(&mut root_opened, roots, &scratch.root_keys);
    let edge_fields = bind_columns(&mut edge_opened, edges, &scratch.edge_keys);
    scratch.root_kinds.clear();
    scratch
        .root_kinds
        .extend(scratch.root_keys.iter().map(|&column| roots.kind(column)));
    let (root_keys, edge_keys) = (root_fields.as_ref(), edge_fields.as_ref());
    let root_part = |row| root_keys.iter().map(move |cursor| cursor.at(row));
    let edge_part = |row| edge_keys.iter().map(move |cursor| cursor.at(row));
    let root_column = ordinal(root_shape, &arguments.root)?;
    let state_column = ordinal(root_shape, &arguments.state)?;
    let [entity, initial] =
        [root_column, state_column].map(|col| open_column(&mut root_opened, roots, col));
    let output_kinds = [root_column, state_column].map(|column| roots.kind(column));
    let transitions = index_edges(
        arguments,
        edges,
        edge_shape,
        edge_keys,
        &mut edge_opened,
        &lattice,
        &mut scratch.edges,
    )?;
    let compare_roots = |left: &RowNumber, right: &RowNumber| {
        root_part(*left)
            .cmp(root_part(*right))
            .then_with(|| entity.at(*left).cmp(&entity.at(*right)))
    };
    sort_roots(&mut scratch.roots, roots.rows(), compare_roots)?;
    let bottom = bottom(&lattice);
    for group in scratch
        .roots
        .chunk_by(|left, right| compare_roots(left, right).is_eq())
    {
        let Some(&first) = group.first() else {
            continue;
        };
        let origin = entity.at(first);
        let root_state = group.iter().try_fold(bottom, |previous, &row| {
            join_states(&lattice, previous, state_id(&lattice, initial.at(row))?)
        })?;
        start(&mut scratch.traversal, first, origin, root_state);
        while let Some(scheduled) = next(&mut scratch.traversal) {
            let from = match scheduled {
                Scheduled::Root(row) => entity.at(row),
                Scheduled::Target(row) => transitions.target.at(row),
            };
            let active = state_word(&lattice, state(&scratch.traversal, from)?)?;
            let compare = |row: RowNumber| {
                edge_part(row)
                    .cmp(root_part(first))
                    .then_with(|| transitions.source.at(row).cmp(&from))
                    .then_with(|| transitions.before.at(row).cmp(&active))
            };
            let start = scratch.edges.partition_point(|&row| compare(row).is_lt());
            let matching = scratch.edges.get(start..).unwrap_or_default();
            for &edge in matching.iter().take_while(|&&row| compare(row).is_eq()) {
                let to = transitions.target.at(edge);
                let after = transitions.after.at(edge);
                if let Some(reached) = reach(&mut scratch.traversal, &lattice, edge, to, after)? {
                    emit(
                        output,
                        &scratch.root_kinds,
                        first,
                        root_keys,
                        &Output {
                            origin,
                            from,
                            to,
                            rank: transitions.rank.at(edge),
                            before: active,
                            reached: state_word(&lattice, reached)?,
                            kinds: output_kinds,
                        },
                    );
                }
            }
        }
    }
    Ok(())
}

item!(Worklist, WorklistArguments);
