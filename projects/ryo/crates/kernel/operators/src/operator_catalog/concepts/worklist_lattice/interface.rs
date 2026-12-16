//! Validate a relation and query its finite order without copying its state words.
use super::schema::Lattice;
use super::schema::LatticeOrder;
use super::schema::StateId;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellWord;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// A bound reader with a reusable finite order index.
pub trait WorklistLatticeSessionServicePort {
    /// Read and validate the selected bound columns, returning the least state when nonempty.
    ///
    /// # Errors
    /// Reject a cyclic or incomplete order without leaving stale joins available.
    fn read_lattice(
        &mut self,
        lower: ColumnNumber,
        upper: ColumnNumber,
    ) -> Result<LatticeOrder, OperatorFault>;
    /// Resolve an external spelling from a root or transition.
    ///
    /// # Errors
    /// Reject unknown words and unvalidated relations.
    fn state_id(&self, word: CellWord) -> Result<StateId, OperatorFault>;
    /// Retrieve an original word from the selected relation.
    ///
    /// # Errors
    /// Reject unknown states and unvalidated relations.
    fn state_word(&self, state: StateId) -> Result<CellWord, OperatorFault>;
    /// Retrieve the unique least upper bound of two known states.
    ///
    /// # Errors
    /// Reject states outside the validated order.
    fn join_states(&self, left: StateId, right: StateId) -> Result<StateId, OperatorFault>;
}

/// Select finite-order validation once for all worklist scans on this worker.
pub trait WorklistLatticeServicePort: Clone + Send + Sync {
    /// Shared worker selection retained across scans.
    type Policy;
    /// Borrow the configured policy for one scan.
    fn lattice_policy(&self) -> &Self::Policy;
    /// A session borrows only this worker's resources for the current step.
    type Session<'a, T: TableColumnsServicePort + 'a>: WorklistLatticeSessionServicePort
        + From<(&'a Self::Policy, &'a T, &'a mut Lattice)>
        + 'a
    where
        Self: 'a;
}
