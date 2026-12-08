//! Finite worklist order and its least-upper-bound table.
use crate::kernels::concepts::columns::schema::row_numbers;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellWord, ColumnNumber, ColumnRead, Count, RowNumber, TableColumns};

/// Dense ordinals index the reflexive, transitive order and its least-upper-bound table.
#[derive(Default, Debug)]
pub(crate) struct Lattice {
    /// Distinct states in ascending numeric order.
    states: Vec<BoundRow>,
    /// A row records all states above one lower bound.
    above: Vec<Reach>,
    /// Least upper bounds of every ordered pair.
    joins: Vec<StateId>,
    /// Number of upper bounds reachable from each state.
    counts: Vec<Count>,
}

/// An original lower or upper bound. Its word stays in the caller's relation.
#[derive(Debug, Clone, Copy)]
enum BoundRow {
    /// Read the lower column of this input row.
    Lower(RowNumber),
    /// Read the upper column of this input row.
    Upper(RowNumber),
}

/// One state in the validated order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct StateId(usize);

/// The borrowed columns that supply every state spelling.
struct Bounds<C> {
    /// Original lower states.
    lower: C,
    /// Original upper states.
    upper: C,
}

/// Resolve a bound directly through the original cursor.
fn bound_word<C>(bounds: &Bounds<C>, source: BoundRow) -> CellWord
where
    C: ColumnRead,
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
    C: ColumnRead,
{
    states
        .binary_search_by_key(&word, |&at| bound_word(bounds, at))
        .map(StateId)
        .map_err(|_position| OperatorFault::NotALattice)
}

/// The validated lattice and the live relation from which its state words resolve.
pub(crate) struct Order<'a, C> {
    /// Borrowed dictionary of finite states.
    bounds: Bounds<C>,
    /// Original locations and computed joins for the current run.
    lattice: &'a Lattice,
    /// Least state of the validated order.
    bottom: StateId,
}

/// Return the least state of this validated order.
pub(crate) const fn bottom<C>(order: &Order<'_, C>) -> StateId {
    order.bottom
}

/// Resolve a state supplied by a root or transition.
pub(crate) fn state_id<C>(order: &Order<'_, C>, word: CellWord) -> Result<StateId, OperatorFault>
where
    C: ColumnRead,
{
    bound_id(&order.bounds, &order.lattice.states, word)
}
/// Read the original word of an internally computed state.
pub(crate) fn state_word<C>(order: &Order<'_, C>, state: StateId) -> Result<CellWord, OperatorFault>
where
    C: ColumnRead,
{
    order
        .lattice
        .states
        .get(state.0)
        .map(|&at| bound_word(&order.bounds, at))
        .ok_or(OperatorFault::NotALattice)
}
/// Retrieve the unique least upper bound of two known states.
pub(crate) fn join_states<C>(
    order: &Order<'_, C>,
    left: StateId,
    right: StateId,
) -> Result<StateId, OperatorFault> {
    order
        .lattice
        .joins
        .get(left.0 * order.lattice.states.len() + right.0)
        .copied()
        .ok_or(OperatorFault::NotALattice)
}

/// Whether the upper state is reachable from the lower state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Reach {
    /// This upper state cannot be reached.
    Absent,
    /// This upper state can be reached.
    Present,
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
    for row in row_numbers(table.rows())? {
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
    for row in row_numbers(table.rows())? {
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
