//! Validate a relation and query its finite order without copying its state words.
use super::schema::StateId;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellWord;

/// A bound reader with a reusable finite order index.
pub(crate) trait WorklistLatticeServicePort {
    /// Read and validate the selected bound columns, returning the least state when nonempty.
    fn read_lattice(
        &mut self,
        lower: ColumnNumber,
        upper: ColumnNumber,
    ) -> Result<Option<StateId>, OperatorFault>;
    /// Resolve an external spelling from a root or transition.
    fn state_id(&self, word: CellWord) -> Result<StateId, OperatorFault>;
    /// Retrieve an original word from the selected relation.
    fn state_word(&self, state: StateId) -> Result<CellWord, OperatorFault>;
    /// Retrieve the unique least upper bound of two known states.
    fn join_states(&self, left: StateId, right: StateId) -> Result<StateId, OperatorFault>;
}
