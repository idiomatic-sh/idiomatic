//! Contract for classifying the field role of a child node under a compound TypeScript holder.
use crate::domain::fields::types::{ChildFamily, ChildIndex, Field};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ryo_language::Instruments as InstrumentsPort;

/// Maps `(holder, child, sibling context)` to its TypeScript-ESTree property role.
pub(crate) trait FieldHoldingServicePort: Clone + Send + Sync + 'static {
    /// Recorder supplied by the worker.
    type Instruments: InstrumentsPort;

    /// Classify a type parameter's name, constraint or default from its marker positions.
    fn type_parameter(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Field;

    /// Role of child `at` (of kind `child`) under parent `holder` when not settled aside.
    fn held(&self, family: &ChildFamily<'_>, at: ChildIndex, holder: Node, child: Kind) -> Field;
}
