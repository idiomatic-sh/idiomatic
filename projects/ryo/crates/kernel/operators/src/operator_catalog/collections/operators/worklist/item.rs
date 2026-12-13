//! Arguments of the worklist operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::column_cache::interface::ColumnCache as _;
use crate::operator_catalog::concepts::column_field::interface::ColumnField as _;
use crate::operator_catalog::concepts::read_columns::interface::ReadColumns as _;
use crate::operator_catalog::concepts::row_numbers::interface::RowNumbers as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::operator_catalog::concepts::step_lookup::interface::StepLookup as _;
use crate::operator_catalog::concepts::write_projection::interface::WriteProjection as _;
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
fn inputs(arguments: &WorklistArguments) -> StepInputs {
    StepInputs(arguments.written_inputs.0.clone())
}

use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, Shape};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &WorklistArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let source = arguments.written_inputs.by_step(shapes, arguments.from)?;
    let edges = arguments.written_inputs.by_step(shapes, arguments.edges)?;
    let lattice = arguments
        .written_inputs
        .by_step(shapes, arguments.lattice)?;
    if arguments.root_keys.len() != arguments.edge_keys.len() {
        return Err(OperatorFault::ShapeMismatch);
    }
    let mut output = source.pick(&arguments.root_keys)?;
    for (key, other) in output.iter().zip(&arguments.edge_keys) {
        if key.kind != edges.named(other)?.kind {
            return Err(OperatorFault::ShapeMismatch);
        }
    }
    let root = source.named(&arguments.root)?.kind;
    let state = source.named(&arguments.state)?.kind;
    for (shape, column, kind) in [
        (edges, &arguments.source, root),
        (edges, &arguments.destination, root),
        (edges, &arguments.order, CellKind::Number),
        (edges, &arguments.before, state),
        (edges, &arguments.after, state),
        (lattice, &arguments.lower, state),
        (lattice, &arguments.upper, state),
    ] {
        if shape.named(column)?.kind != kind {
            return Err(OperatorFault::ShapeMismatch);
        }
    }
    output.extend([
        arguments.root.field(root),
        arguments.source.field(root),
        arguments.destination.field(root),
        arguments.order.field(CellKind::Number),
        arguments.before.field(state),
        arguments.output.field(state),
    ]);
    Ok(output.into())
}

use ryo_table::{ColumnNumber, ColumnRead as _, RowNumber, TableColumns, TableWrite};

use crate::operator_catalog::concepts::worklist_lattice::schema::{
    BoundRow, Bounds, Lattice, Order, Reach, StateId,
};

use crate::operator_catalog::concepts::columns::schema::ShapedInput;
use crate::operator_catalog::concepts::worklist_traversal::schema::{
    Scheduled, Transition, TransitionOutput, Traversal,
};

/// Resolve a bound directly through the original cursor.
fn bound_word<C>(bounds: &Bounds<C>, source: BoundRow) -> ryo_table::CellWord
where
    C: ryo_table::ColumnRead,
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
    word: ryo_table::CellWord,
) -> Result<StateId, OperatorFault>
where
    C: ryo_table::ColumnRead,
{
    states
        .binary_search_by_key(&word, |&at| bound_word(bounds, at))
        .map(StateId)
        .map_err(|_position| OperatorFault::NotALattice)
}

/// Return the least state of this validated order.
pub(crate) const fn bottom<C>(order: &Order<'_, C>) -> StateId {
    order.bottom
}

/// Resolve a state supplied by a root or transition.
pub(crate) fn state_id<C>(
    order: &Order<'_, C>,
    word: ryo_table::CellWord,
) -> Result<StateId, OperatorFault>
where
    C: ryo_table::ColumnRead,
{
    bound_id(&order.bounds, &order.lattice.states, word)
}

/// Read the original word of an internally computed state.
pub(crate) fn state_word<C>(
    order: &Order<'_, C>,
    state: StateId,
) -> Result<ryo_table::CellWord, OperatorFault>
where
    C: ryo_table::ColumnRead,
{
    let Some(&at) = order.lattice.states.get(state.0) else {
        return Err(OperatorFault::NotALattice);
    };
    Ok(bound_word(&order.bounds, at))
}

/// Retrieve the unique least upper bound of two known states.
pub(crate) fn join_states<C>(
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
fn close_order(order: &mut [Reach], states: ryo_table::Count) -> Result<(), OperatorFault> {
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
fn fill_joins(lattice: &mut Lattice, states: ryo_table::Count) -> Result<StateId, OperatorFault> {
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
        rows.clone().map(|row| {
            ryo_table::Count::from(row.iter().filter(|&&up| up == Reach::Present).count())
        }),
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
pub(crate) fn read_lattice<'a, T>(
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
    for row in table.rows().row_numbers()? {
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
    for row in table.rows().row_numbers()? {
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
pub(crate) fn start(
    traversal: &mut Traversal,
    first: RowNumber,
    origin: ryo_table::CellWord,
    state: StateId,
) {
    traversal.held.clear();
    let _: Option<StateId> = traversal.held.insert(origin, state);
    traversal.queue.clear();
    traversal.queue.push_back(Scheduled::Root(first));
    traversal.emitted.clear();
}

/// Take the next vertex in transition discovery order.
pub(crate) fn next(traversal: &mut Traversal) -> Option<Scheduled> {
    traversal.queue.pop_front()
}

/// Every queued vertex has an active state.
pub(crate) fn state(
    traversal: &Traversal,
    from: ryo_table::CellWord,
) -> Result<StateId, OperatorFault> {
    let Some(&held) = traversal.held.get(&from) else {
        return Err(OperatorFault::NotALattice);
    };
    Ok(held)
}

/// Schedule an increased state and report each physical transition at that state once.
pub(crate) fn reach(
    traversal: &mut Traversal,
    lattice: &Order<'_, impl ryo_table::ColumnRead>,
    edge: RowNumber,
    to: ryo_table::CellWord,
    after: ryo_table::CellWord,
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
pub(crate) fn emit(
    writer: &mut impl TableWrite,
    kinds: &[CellKind],
    first: RowNumber,
    keys: &[impl ryo_table::ColumnRead],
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

/// Shrink oversized worklist scratch buffers back to `cap` at file boundaries; small files do no work.
pub(crate) fn shrink_to_cap(queue: &mut WorkQueue, cap: ryo_table::Count) {
    let limit = usize::from(cap);
    if queue.roots.capacity() > limit {
        queue.roots.clear();
        queue.roots.shrink_to(limit);
    }
    if queue.edges.capacity() > limit {
        queue.edges.clear();
        queue.edges.shrink_to(limit);
    }
    if queue.lattice.states.capacity() > limit {
        queue.lattice.states.clear();
        queue.lattice.states.shrink_to(limit);
    }
    if queue.lattice.above.capacity() > limit {
        queue.lattice.above.clear();
        queue.lattice.above.shrink_to(limit);
    }
    if queue.lattice.joins.capacity() > limit {
        queue.lattice.joins.clear();
        queue.lattice.joins.shrink_to(limit);
    }
    if queue.lattice.counts.capacity() > limit {
        queue.lattice.counts.clear();
        queue.lattice.counts.shrink_to(limit);
    }
    if queue.traversal.held.capacity() > limit {
        queue.traversal.held.clear();
        queue.traversal.held.shrink_to(limit);
    }
    if queue.traversal.queue.capacity() > limit {
        queue.traversal.queue.clear();
        queue.traversal.queue.shrink_to(limit);
    }
    if queue.traversal.emitted.capacity() > limit {
        queue.traversal.emitted.clear();
        queue.traversal.emitted.shrink_to(limit);
    }
}

/// Validate every transition, then order the reusable relation index for lookup.
fn order_edges(
    ordered: &mut Vec<RowNumber>,
    rows: ryo_table::RowCount,
    validate: impl Fn(RowNumber) -> Result<(), OperatorFault>,
    compare: impl Fn(&RowNumber, &RowNumber) -> std::cmp::Ordering,
) -> Result<(), OperatorFault> {
    ordered.clear();
    for row in rows.row_numbers()? {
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
        target.push(shape.ordinal(name)?);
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
    target.extend(rows.row_numbers()?);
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
    edge_shape: &Shape,
    edge_keys: &[impl ryo_table::ColumnRead],
    opened: &mut crate::operator_catalog::concepts::columns::schema::OpenedColumns<'a, E>,
    lattice: &Order<'_, C>,
    ordered: &mut Vec<RowNumber>,
) -> Result<EdgeColumns<E::Cursor<'a>>, OperatorFault>
where
    E: TableColumns,
    C: ryo_table::ColumnRead,
{
    let edge_part = |row| edge_keys.iter().map(move |cursor| cursor.at(row));
    let source = opened.open_column(edge_shape.ordinal(&arguments.source)?);
    let target = opened.open_column(edge_shape.ordinal(&arguments.destination)?);
    let before = opened.open_column(edge_shape.ordinal(&arguments.before)?);
    let after = opened.open_column(edge_shape.ordinal(&arguments.after)?);
    let rank = opened.open_column(edge_shape.ordinal(&arguments.order)?);
    order_edges(
        ordered,
        opened.reader().rows(),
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
pub(super) fn run(
    arguments: &WorklistArguments,
    ShapedInput {
        rows: roots,
        shape: root_shape,
    }: ShapedInput<'_, impl TableColumns>,
    ShapedInput {
        rows: edges,
        shape: edge_shape,
    }: ShapedInput<'_, impl TableColumns>,
    ShapedInput {
        rows: order,
        shape: lattice_shape,
    }: ShapedInput<'_, impl TableColumns>,
    output: &mut impl TableWrite,
    scratch: &mut WorkQueue,
) -> Result<(), OperatorFault> {
    let Some(lattice) = read_lattice(
        &mut scratch.lattice,
        order,
        lattice_shape.ordinal(&arguments.lower)?,
        lattice_shape.ordinal(&arguments.upper)?,
    )?
    else {
        return empty_lattice(roots.rows(), edges.rows());
    };
    select_keys(&mut scratch.root_keys, root_shape, &arguments.root_keys)?;
    select_keys(&mut scratch.edge_keys, edge_shape, &arguments.edge_keys)?;
    let (mut root_opened, mut edge_opened) = (roots.opened_columns(), edges.opened_columns());
    let root_fields = root_opened.bind_columns(&scratch.root_keys);
    let edge_fields = edge_opened.bind_columns(&scratch.edge_keys);
    scratch.root_kinds.clear();
    scratch
        .root_kinds
        .extend(scratch.root_keys.iter().map(|&column| roots.kind(column)));
    let (root_keys, edge_keys) = (root_fields.as_ref(), edge_fields.as_ref());
    let root_part = |row| root_keys.iter().map(move |cursor| cursor.at(row));
    let edge_part = |row| edge_keys.iter().map(move |cursor| cursor.at(row));
    let root_column = root_shape.ordinal(&arguments.root)?;
    let state_column = root_shape.ordinal(&arguments.state)?;
    let [entity, initial] = [root_column, state_column].map(|col| root_opened.open_column(col));
    let output_kinds = [root_column, state_column].map(|column| roots.kind(column));
    let transitions = index_edges(
        arguments,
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
}

item!(Worklist, WorklistArguments);

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::WorklistKernel for Owner
{
    type Arguments = WorklistArguments;
    type Scratch = WorkQueue;
    /// Propagate state transitions from roots over the supplied lattice.
    fn write_worklist(
        &self,
        arguments: &WorklistArguments,
        roots: ShapedInput<'_, impl TableColumns>,
        edges: ShapedInput<'_, impl TableColumns>,
        lattice: ShapedInput<'_, impl TableColumns>,
        out: &mut impl TableWrite,
        scratch: &mut WorkQueue,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                run(arguments, roots, edges, lattice, out, scratch)
            })
    }
}
