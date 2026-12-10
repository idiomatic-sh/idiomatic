//! Contract for classifying the field role of a child node under a compound TypeScript holder.

use crate::domain::fields::types::{ChildFamily, ChildIndex, Field};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;

/// Maps `(holder, child, sibling context)` to its TypeScript-ESTree property role.
pub(crate) trait FieldHolding {
    /// Role of child `at` (of kind `child`) under parent `holder` when not settled aside.
    fn held(&self, family: &ChildFamily<'_>, at: ChildIndex, holder: Node, child: Kind) -> Field;
}
