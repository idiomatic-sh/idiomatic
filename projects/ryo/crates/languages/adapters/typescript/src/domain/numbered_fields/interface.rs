//! Contract for deciding the field role of each child during numbered tree writing.
use crate::domain::fields::types::{ChildFamily, ChildIndex, Field};
use ryo_language::Instruments as InstrumentsPort;

/// Computes the grammar field role of one child within its parent's sibling slice.
pub(crate) trait NumberedFieldsServicePort: Clone + Send + Sync + 'static {
    /// Recorder supplied by the worker.
    type Instruments: InstrumentsPort;

    /// Resolve a call or constructor's callee and arguments after excluding type arguments.
    fn invocation(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Field;
    /// Returns the role of child `at` under its parent in `family`.
    fn field_of_child(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Field;
}
