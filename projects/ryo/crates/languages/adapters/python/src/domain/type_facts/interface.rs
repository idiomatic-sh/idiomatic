//! The `type_facts` concept's interface.

use crate::domain::expression_types::types::Resolution;
use crate::domain::node::types::SyntaxFile;
use crate::domain::nodes::types::Node;
use ruff_python_ast::AnyNodeRef;

/// The `type_facts` concept interface.
pub(crate) trait TypeFacts {
    /// Combine branch results while preserving known subtype relationships.
    fn union(&self, left: Resolution, right: Resolution) -> Resolution;
    /// Infer a result for the supported binary operations.
    fn binary(&self, op: Node, left: &Resolution, right: &Resolution) -> Resolution;
    /// The basic type of `node` from its own syntax, its operands' types read from `known` by their ids; unknown for any node the
    /// syntax alone gives no type.
    #[must_use = "caller stores the resolved basic type for this syntax node"]
    fn resolution(&self, node: AnyNodeRef<'_>, known: &[Resolution]) -> Resolution;

    /// Writes the basic type of every syntax node of `file` into `types`, by place: one pass from the last node to the first, so an
    /// operand's type is known before the operation's is asked.
    fn resolutions(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        types: &mut Vec<Resolution>,
    );
}
