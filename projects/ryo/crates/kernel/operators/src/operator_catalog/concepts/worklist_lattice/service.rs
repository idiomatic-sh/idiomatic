//! Collect the finite order and resolve states against their original relation.
use super::interface::WorklistLatticeServicePort;
use super::schema::{BoundRow, Lattice, Reach, StateId};
use crate::operator_catalog::concepts::columns::schema::RowNumbers;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellWord, Count};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;

/// One borrowed table and the currently validated pair of bound columns.
pub(super) struct WorklistLatticeService<'a, I, T: TableColumns> {
    /// Instrument validation once per relation.
    kit: &'a I,
    /// Relation whose state spellings stay in place.
    table: &'a T,
    /// Index retained by this worker.
    index: &'a mut Lattice,
    /// Open only after the relation has passed validation.
    bounds: Option<[T::Cursor<'a>; 2]>,
}

impl<'a, I: Instruments, T: TableColumns> WorklistLatticeService<'a, I, T> {
    /// Start with no validated order.
    pub(super) const fn new(kit: &'a I, table: &'a T, index: &'a mut Lattice) -> Self {
        Self {
            kit,
            table,
            index,
            bounds: None,
        }
    }
}

impl<I: Instruments, T: TableColumns> WorklistLatticeServicePort
    for WorklistLatticeService<'_, I, T>
{
    fn read_lattice(
        &mut self,
        lower: ColumnNumber,
        upper: ColumnNumber,
    ) -> Result<Option<StateId>, OperatorFault> {
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::read_lattice)).into(),
            || {
                self.bounds = None;
                let table = self.table;
                let lattice = &mut *self.index;
                let low = table.column(lower);
                let high = if lower == upper {
                    low
                } else {
                    table.column(upper)
                };
                let word = |at| match at {
                    BoundRow::Lower(row) => low.at(row),
                    BoundRow::Upper(row) => high.at(row),
                };
                lattice.states.clear();
                for row in RowNumbers::try_from(table.rows())? {
                    lattice
                        .states
                        .extend([BoundRow::Lower(row), BoundRow::Upper(row)]);
                }
                lattice.states.sort_unstable_by_key(|&at| word(at));
                lattice.states.dedup_by_key(|at| word(*at));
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
                let locate = |value| {
                    lattice
                        .states
                        .binary_search_by_key(&value, |&at| word(at))
                        .map_err(|_position| OperatorFault::NotALattice)
                };
                for row in RowNumbers::try_from(table.rows())? {
                    let from = locate(low.at(row))?;
                    let to = locate(high.at(row))?;
                    *lattice
                        .above
                        .get_mut(from * size + to)
                        .ok_or(OperatorFault::NotALattice)? = Reach::Present;
                }
                close_order(&mut lattice.above, size.into())?;
                let bottom = fill_joins(lattice, size.into())?;

                self.bounds = Some([low, high]);
                Ok(Some(bottom))
            },
        )
    }
    fn state_id(&self, word: CellWord) -> Result<StateId, OperatorFault> {
        let [low, high] = self.bounds.ok_or(OperatorFault::NotALattice)?;
        self.index
            .states
            .binary_search_by_key(&word, |&at| match at {
                BoundRow::Lower(row) => low.at(row),
                BoundRow::Upper(row) => high.at(row),
            })
            .map(StateId)
            .map_err(|_position| OperatorFault::NotALattice)
    }
    fn state_word(&self, state: StateId) -> Result<CellWord, OperatorFault> {
        let [low, high] = self.bounds.ok_or(OperatorFault::NotALattice)?;
        let &at = self
            .index
            .states
            .get(state.0)
            .ok_or(OperatorFault::NotALattice)?;
        Ok(match at {
            BoundRow::Lower(row) => low.at(row),
            BoundRow::Upper(row) => high.at(row),
        })
    }
    fn join_states(&self, left: StateId, right: StateId) -> Result<StateId, OperatorFault> {
        let size = self.index.states.len();
        if self.bounds.is_none() || left.0 >= size || right.0 >= size {
            return Err(OperatorFault::NotALattice);
        }
        self.index
            .joins
            .get(left.0 * size + right.0)
            .copied()
            .ok_or(OperatorFault::NotALattice)
    }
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
