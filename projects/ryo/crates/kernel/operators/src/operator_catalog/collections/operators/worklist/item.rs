//! Catalog and execution behavior for the worklist operator.
use super::types::WorkQueue;
use crate::kernels::concepts::columns::schema::OpenedColumns;
use crate::kernels::concepts::worklist_kernel::interface::WorklistKernelServicePort;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::interface::{ColumnsServicePort, PairIo};
use crate::operator_catalog::concepts::columns::schema::{FieldIndex, NamedField, SelectedFields};
use crate::operator_catalog::concepts::columns::schema::{RowNumbers, StepShape};
use crate::operator_catalog::concepts::row_output::interface::RowOutputServicePort as _;
use crate::operator_catalog::concepts::worklist_lattice::schema::{
    BoundRow, Bounds, Lattice, Order, Reach, StateId,
};
use crate::operator_catalog::concepts::worklist_traversal::schema::{
    Scheduled, Transition, TransitionOutput, Traversal,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::WorklistArguments;
use instrumentation::Instruments as _;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, RowCount, RowNumber, ShapeColumn,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_table::table_write::interface::TableWriteServicePort as TableWrite;
use std::cmp::Ordering;

/// The input steps read by this call, in written order.
fn inputs(arguments: &WorklistArguments) -> StepInputs {
    StepInputs(arguments.written_inputs.0.clone())
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &WorklistArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let input = |step| {
        <&Shape>::try_from(StepShape {
            source: (&arguments.written_inputs, step),
            shapes,
        })
    };
    let source = input(arguments.from)?;
    let edges = input(arguments.edges)?;
    let lattice = input(arguments.lattice)?;
    if arguments.root_keys.len() != arguments.edge_keys.len() {
        return Err(OperatorFault::ShapeMismatch);
    }
    let mut output = Vec::try_from(SelectedFields(source, &arguments.root_keys))?;
    for (key, other) in output.iter().zip(&arguments.edge_keys) {
        if key.kind != <&ShapeColumn>::try_from(NamedField(edges, other))?.kind {
            return Err(OperatorFault::ShapeMismatch);
        }
    }
    let root = <&ShapeColumn>::try_from(NamedField(source, &arguments.root))?.kind;
    let state = <&ShapeColumn>::try_from(NamedField(source, &arguments.state))?.kind;
    for (shape, column, kind) in [
        (edges, &arguments.source, root),
        (edges, &arguments.destination, root),
        (edges, &arguments.order, CellKind::Number),
        (edges, &arguments.before, state),
        (edges, &arguments.after, state),
        (lattice, &arguments.lower, state),
        (lattice, &arguments.upper, state),
    ] {
        if <&ShapeColumn>::try_from(NamedField(shape, column))?.kind != kind {
            return Err(OperatorFault::ShapeMismatch);
        }
    }
    output.extend([
        ShapeColumn {
            name: arguments.root.clone(),
            kind: root,
        },
        ShapeColumn {
            name: arguments.source.clone(),
            kind: root,
        },
        ShapeColumn {
            name: arguments.destination.clone(),
            kind: root,
        },
        ShapeColumn {
            name: arguments.order.clone(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: arguments.before.clone(),
            kind: state,
        },
        ShapeColumn {
            name: arguments.output.clone(),
            kind: state,
        },
    ]);
    Ok(output.into())
}

/// Resolve a bound directly through the original cursor.
fn bound_word<C>(bounds: &Bounds<C>, source: BoundRow) -> CellWord
where
    C: ColumnReadServicePort,
{
    match source {
        BoundRow::Lower(row) => bounds.lower.at(row),
        BoundRow::Upper(row) => bounds.upper.at(row),
    }
}

/// Look up an external state in the sorted source positions.
fn bound_id<C>(
    bounds: &Bounds<C>,
    states: &[BoundRow],
    word: CellWord,
) -> Result<StateId, OperatorFault>
where
    C: ColumnReadServicePort,
{
    states
        .binary_search_by_key(&word, |&at| bound_word(bounds, at))
        .map(StateId)
        .map_err(|_position| OperatorFault::NotALattice)
}

/// Return the least state of this validated order.
pub(super) const fn bottom<C>(order: &Order<'_, C>) -> StateId {
    order.bottom
}

/// Resolve a state supplied by a root or transition.
pub(super) fn state_id<C>(order: &Order<'_, C>, word: CellWord) -> Result<StateId, OperatorFault>
where
    C: ColumnReadServicePort,
{
    bound_id(&order.bounds, &order.lattice.states, word)
}

/// Read the original word of an internally computed state.
pub(super) fn state_word<C>(order: &Order<'_, C>, state: StateId) -> Result<CellWord, OperatorFault>
where
    C: ColumnReadServicePort,
{
    let Some(&at) = order.lattice.states.get(state.0) else {
        return Err(OperatorFault::NotALattice);
    };
    Ok(bound_word(&order.bounds, at))
}

/// Retrieve the unique least upper bound of two known states.
pub(super) fn join_states<C>(
    order: &Order<'_, C>,
    left: StateId,
    right: StateId,
) -> Result<StateId, OperatorFault> {
    let Some(&joined) = order
        .lattice
        .joins
        .get(left.0 * order.lattice.states.len() + right.0)
    else {
        return Err(OperatorFault::NotALattice);
    };
    Ok(joined)
}

/// Propagate each pivot's known successors to all states which can reach it.
fn close_order(order: &mut [Reach], states: Count) -> Result<(), OperatorFault> {
    let size = usize::from(states);
    for via in 0..size {
        let (before, rest) = order
            .split_at_mut_checked(via * size)
            .ok_or(OperatorFault::NotALattice)?;
        let (pivot, after) = rest
            .split_at_mut_checked(size)
            .ok_or(OperatorFault::NotALattice)?;
        for row in before
            .chunks_exact_mut(size)
            .chain(after.chunks_exact_mut(size))
        {
            if row.get(via) == Some(&Reach::Present) {
                for (value, &reachable) in row.iter_mut().zip(pivot.iter()) {
                    *value = (*value).max(reachable);
                }
            }
        }
    }
    Ok(())
}

/// Validate antisymmetry and find a least upper bound for every pair of states.
fn fill_joins(lattice: &mut Lattice, states: Count) -> Result<StateId, OperatorFault> {
    let size = usize::from(states);
    let rows = lattice.above.chunks_exact(size);
    for (index, row) in rows.clone().enumerate() {
        if row
            .iter()
            .zip(rows.clone())
            .take(index)
            .any(|(&forward, back)| {
                forward == Reach::Present && back.get(index) == Some(&Reach::Present)
            })
        {
            return Err(OperatorFault::NotALattice);
        }
    }
    lattice.counts.clear();
    lattice.counts.extend(
        rows.clone()
            .map(|row| Count::from(row.iter().filter(|&&up| up == Reach::Present).count())),
    );
    let bottom = lattice
        .counts
        .iter()
        .position(|&count| count == states)
        .map(StateId)
        .ok_or(OperatorFault::NotALattice)?;
    lattice.joins.clear();
    for left in rows.clone() {
        for right in rows.clone() {
            let common = left.iter().zip(right).map(|(&left_up, &right_up)| {
                left_up == Reach::Present && right_up == Reach::Present
            });
            let (_, (least, state)) = common
                .clone()
                .zip(&lattice.counts)
                .zip(rows.clone().zip(0..size))
                .filter(|((upper, _), _)| *upper)
                .max_by_key(|((_, count), _)| *count)
                .ok_or(OperatorFault::NotALattice)?;
            if common
                .zip(least)
                .any(|(needed, &reachable)| needed && reachable == Reach::Absent)
            {
                return Err(OperatorFault::NotALattice);
            }
            lattice.joins.push(StateId(state));
        }
    }
    Ok(bottom)
}

/// Collect the finite lattice, checking the order before processing any roots.
pub(super) fn read_lattice<'a, T>(
    lattice: &'a mut Lattice,
    table: &'a T,
    lower: ColumnNumber,
    upper: ColumnNumber,
) -> Result<Option<Order<'a, T::Cursor<'a>>>, OperatorFault>
where
    T: TableColumns,
{
    let low = table.column(lower);
    let high = if upper == lower {
        low
    } else {
        table.column(upper)
    };
    let bounds = Bounds {
        lower: low,
        upper: high,
    };
    lattice.states.clear();
    for row in RowNumbers::try_from(table.rows())? {
        lattice
            .states
            .extend([BoundRow::Lower(row), BoundRow::Upper(row)]);
    }
    lattice
        .states
        .sort_unstable_by_key(|&at| bound_word(&bounds, at));
    lattice.states.dedup_by_key(|at| bound_word(&bounds, *at));
    let size = lattice.states.len();
    if size == 0 {
        return Ok(None);
    }
    let cells = size.checked_mul(size).ok_or(OperatorFault::NotALattice)?;
    lattice.above.clear();
    lattice.above.resize(cells, Reach::Absent);
    for diagonal in lattice.above.iter_mut().step_by(size + 1) {
        *diagonal = Reach::Present;
    }
    for row in RowNumbers::try_from(table.rows())? {
        let from = bound_id(&bounds, &lattice.states, bounds.lower.at(row))?.0;
        let to = bound_id(&bounds, &lattice.states, bounds.upper.at(row))?.0;
        *lattice
            .above
            .get_mut(from * size + to)
            .ok_or(OperatorFault::NotALattice)? = Reach::Present;
    }
    close_order(&mut lattice.above, size.into())?;
    let bottom = fill_joins(lattice, size.into())?;
    Ok(Some(Order {
        bounds,
        lattice,
        bottom,
    }))
}

/// Begin a root independently of earlier successes and refusals.
pub(super) fn start(traversal: &mut Traversal, first: RowNumber, origin: CellWord, state: StateId) {
    traversal.held.clear();
    let _: Option<StateId> = traversal.held.insert(origin, state);
    traversal.queue.clear();
    traversal.queue.push_back(Scheduled::Root(first));
    traversal.emitted.clear();
}

/// Take the next vertex in transition discovery order.
pub(super) fn next(traversal: &mut Traversal) -> Option<Scheduled> {
    traversal.queue.pop_front()
}

/// Every queued vertex has an active state.
pub(super) fn state(traversal: &Traversal, from: CellWord) -> Result<StateId, OperatorFault> {
    let Some(&held) = traversal.held.get(&from) else {
        return Err(OperatorFault::NotALattice);
    };
    Ok(held)
}

/// Schedule an increased state and report each physical transition at that state once.
pub(super) fn reach(
    traversal: &mut Traversal,
    lattice: &Order<'_, impl ColumnReadServicePort>,
    edge: RowNumber,
    to: CellWord,
    after: CellWord,
) -> Result<Option<StateId>, OperatorFault> {
    let old = traversal.held.entry(to).or_insert(bottom(lattice));
    let reached = join_states(lattice, *old, state_id(lattice, after)?)?;
    if reached != *old {
        *old = reached;
        traversal.queue.push_back(Scheduled::Target(edge));
    }
    Ok(traversal
        .emitted
        .insert(Transition { edge, reached })
        .then_some(reached))
}

/// Forward the original partition columns and the six computed transition fields to the writer.
pub(super) fn emit(
    writer: &mut impl TableWrite,
    kinds: &[CellKind],
    first: RowNumber,
    keys: &[impl ColumnReadServicePort],
    row: &TransitionOutput,
) {
    let prefix = keys.len();
    writer.append_row(
        (prefix + 6).into(),
        |column| {
            let slot = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
            if let Some(&kind) = kinds.get(slot) {
                return kind;
            }
            match slot - prefix {
                0..=2 => row.kinds[0],
                3 => CellKind::Number,
                _ => row.kinds[1],
            }
        },
        |column| {
            let slot = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
            if let Some(cursor) = keys.get(slot) {
                return cursor.at(first);
            }
            match slot - prefix {
                0 => row.origin,
                1 => row.from,
                2 => row.to,
                3 => row.rank,
                4 => row.before,
                _ => row.reached,
            }
        },
    );
}

/// Validate every transition, then order the reusable relation index for lookup.
fn order_edges(
    ordered: &mut Vec<RowNumber>,
    rows: RowCount,
    validate: impl Fn(RowNumber) -> Result<(), OperatorFault>,
    compare: impl Fn(&RowNumber, &RowNumber) -> Ordering,
) -> Result<(), OperatorFault> {
    ordered.clear();
    for row in RowNumbers::try_from(rows)? {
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
    names: &[ColumnName],
) -> Result<(), OperatorFault> {
    target.clear();
    for name in names {
        target.push(ColumnNumber::try_from(FieldIndex(shape, name))?);
    }
    Ok(())
}

/// Sort row ordinals in partition and root order without copying table cells.
fn root_groups(
    target: &mut Vec<RowNumber>,
    rows: RowCount,
    compare: impl Fn(&RowNumber, &RowNumber) -> Ordering,
) -> Result<impl Iterator<Item = &[RowNumber]>, OperatorFault> {
    target.clear();
    target.extend(RowNumbers::try_from(rows)?);
    target.sort_unstable_by(&compare);
    Ok(target.chunk_by(move |left, right| compare(left, right).is_eq()))
}

/// An empty lattice supports only an empty traversal.
fn empty_lattice(roots: RowCount, edges: RowCount) -> Result<(), OperatorFault> {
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
    edge_keys: &[impl ColumnReadServicePort],
    opened: &mut OpenedColumns<E::Cursor<'a>>,
    lattice: &Order<'_, C>,
    ordered: &mut Vec<RowNumber>,
) -> Result<EdgeColumns<E::Cursor<'a>>, OperatorFault>
where
    E: TableColumns,
    C: ColumnReadServicePort,
{
    let edge_part = |row| edge_keys.iter().map(move |cursor| cursor.at(row));
    let source = edges.open_column(
        opened,
        ColumnNumber::try_from(FieldIndex(edge_shape, &arguments.source))?,
    );
    let target = edges.open_column(
        opened,
        ColumnNumber::try_from(FieldIndex(edge_shape, &arguments.destination))?,
    );
    let before = edges.open_column(
        opened,
        ColumnNumber::try_from(FieldIndex(edge_shape, &arguments.before))?,
    );
    let after = edges.open_column(
        opened,
        ColumnNumber::try_from(FieldIndex(edge_shape, &arguments.after))?,
    );
    let rank = edges.open_column(
        opened,
        ColumnNumber::try_from(FieldIndex(edge_shape, &arguments.order))?,
    );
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

item!(WorklistItem, Worklist, WorklistArguments);

impl<'scan, Session> WorklistKernelServicePort for Session
where
    Session: ColumnsServicePort<'scan, 1>,
    Session::Writer: TableWrite,
{
    type Arguments = WorklistArguments;
    type Scratch = WorkQueue;
    /// Propagate state transitions from roots over the supplied lattice.
    fn write_worklist(
        &mut self,
        arguments: &WorklistArguments,
        root_shape: &Shape,
        edge_shape: &Shape,
        lattice_shape: &Shape,
        scratch: &mut WorkQueue,
    ) -> Result<(), OperatorFault> {
        self.recorder()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                let PairIo {
                    left: roots,
                    right: edges,
                    related: [order],
                    writer: output,
                } = self.active_pair();
                let Some(lattice) = read_lattice(
                    &mut scratch.lattice,
                    order,
                    ColumnNumber::try_from(FieldIndex(lattice_shape, &arguments.lower))?,
                    ColumnNumber::try_from(FieldIndex(lattice_shape, &arguments.upper))?,
                )?
                else {
                    return empty_lattice(roots.rows(), edges.rows());
                };
                select_keys(&mut scratch.root_keys, root_shape, &arguments.root_keys)?;
                select_keys(&mut scratch.edge_keys, edge_shape, &arguments.edge_keys)?;
                let (mut root_opened, mut edge_opened) =
                    (OpenedColumns::default(), OpenedColumns::default());
                let root_fields = roots.bind_columns(&mut root_opened, &scratch.root_keys);
                let edge_fields = edges.bind_columns(&mut edge_opened, &scratch.edge_keys);
                scratch.root_kinds.clear();
                scratch
                    .root_kinds
                    .extend(scratch.root_keys.iter().map(|&column| roots.kind(column)));
                let (root_keys, edge_keys) = (root_fields.as_ref(), edge_fields.as_ref());
                let root_part = |row| root_keys.iter().map(move |cursor| cursor.at(row));
                let edge_part = |row| edge_keys.iter().map(move |cursor| cursor.at(row));
                let root_column = ColumnNumber::try_from(FieldIndex(root_shape, &arguments.root))?;
                let state_column =
                    ColumnNumber::try_from(FieldIndex(root_shape, &arguments.state))?;
                let [entity, initial] =
                    [root_column, state_column].map(|col| roots.open_column(&mut root_opened, col));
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
                let groups = root_groups(&mut scratch.roots, roots.rows(), |left, right| {
                    root_part(*left)
                        .cmp(root_part(*right))
                        .then_with(|| entity.at(*left).cmp(&entity.at(*right)))
                })?;
                let bottom = bottom(&lattice);
                for group in groups {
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
                            if let Some(reached) =
                                reach(&mut scratch.traversal, &lattice, edge, to, after)?
                            {
                                emit(
                                    output,
                                    &scratch.root_kinds,
                                    first,
                                    root_keys,
                                    &TransitionOutput {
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
            })
    }
}
