//! Collect the finite order and resolve states against their original relation.
use super::interface::WorklistLatticeServicePort;
use super::interface::WorklistLatticeSessionServicePort;
use super::schema::LatticeOrder;
use super::schema::{BoundRow, Lattice, Reach, StateId};
use crate::operator_catalog::concepts::paired_columns::schema::RowNumbers;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellWord, Count};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;

/// Borrow the source only for the lifetime of the scan.
pub(super) struct LatticeRelation<'a, T: TableColumns> {
    /// Relation whose state spellings stay in place.
    table: &'a T,
    /// Retained index reused across scans.
    index: &'a mut Lattice,
    /// Available only after validation.
    bounds: Option<[T::Cursor<'a>; 2]>,
}
/// A configured worker lends its observer to each active lattice session.
#[derive(Clone)]
pub(super) struct WorklistLatticeService<I, A> {
    /// Observer chosen at worker assembly.
    kit: I,
    /// Input borrowed during a scan, empty between scans.
    active: A,
}
impl<I: Instruments> WorklistLatticeService<I, ()> {
    /// Configure this worker before opening its first scan.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit, active: () }
    }
}
impl<I: Instruments> WorklistLatticeServicePort for WorklistLatticeService<I, ()> {
    type Policy = I;
    fn lattice_policy(&self) -> &I {
        &self.kit
    }
    type Session<'a, T: TableColumns + 'a>
        = WorklistLatticeService<&'a I, LatticeRelation<'a, T>>
    where
        Self: 'a;
}
impl<'a, I: Instruments, T: TableColumns + 'a> From<(&'a I, &'a T, &'a mut Lattice)>
    for WorklistLatticeService<&'a I, LatticeRelation<'a, T>>
{
    fn from((kit, table, index): (&'a I, &'a T, &'a mut Lattice)) -> Self {
        Self {
            kit,
            active: LatticeRelation {
                table,
                index,
                bounds: None,
            },
        }
    }
}
impl<'a, I: Instruments, T: TableColumns + 'a> WorklistLatticeSessionServicePort
    for WorklistLatticeService<&'a I, LatticeRelation<'a, T>>
{
    fn read_lattice(
        &mut self,
        lower: ColumnNumber,
        upper: ColumnNumber,
    ) -> Result<LatticeOrder, OperatorFault> {
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::read_lattice)).into(),
            || {
                self.active.bounds = None;
                let table = self.active.table;
                let lattice = &mut *self.active.index;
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
                    return Ok(LatticeOrder::Empty);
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

                self.active.bounds = Some([low, high]);
                Ok(LatticeOrder::Bottom(bottom))
            },
        )
    }
    fn state_id(&self, word: CellWord) -> Result<StateId, OperatorFault> {
        let [low, high] = self.active.bounds.ok_or(OperatorFault::NotALattice)?;
        self.active
            .index
            .states
            .binary_search_by_key(&word, |&at| match at {
                BoundRow::Lower(row) => low.at(row),
                BoundRow::Upper(row) => high.at(row),
            })
            .map(StateId)
            .map_err(|_position| OperatorFault::NotALattice)
    }
    fn state_word(&self, state: StateId) -> Result<CellWord, OperatorFault> {
        let [low, high] = self.active.bounds.ok_or(OperatorFault::NotALattice)?;
        let &at = self
            .active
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
        let size = self.active.index.states.len();
        if self.active.bounds.is_none() || left.0 >= size || right.0 >= size {
            return Err(OperatorFault::NotALattice);
        }
        self.active
            .index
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
