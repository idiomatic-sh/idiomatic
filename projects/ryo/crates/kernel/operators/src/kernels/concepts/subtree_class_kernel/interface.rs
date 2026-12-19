//! Classify the input rows by their ordered subtrees.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Classify the input rows by their ordered subtrees.
pub(crate) trait SubtreeClassKernelServicePort {
    /// Authored traversal arguments.
    type Arguments;
    /// Classify the input rows by their ordered subtrees.
    fn write_subtree_class(
        &mut self,
        arguments: &Self::Arguments,
        shapes: &[Shape],
    ) -> Result<(), OperatorFault>;
}
