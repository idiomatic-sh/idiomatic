//! Contract for filling structural expression-shape equivalence classes directly from `FileTree`.

use super::types::TreeShapeInput;
use crate::domain::model::types::ShapeTable;
use ryo_language::{Dictionary, ExpressionShapeRow, Rows};

/// Computes bottom-up expression-shape equivalence classes for a walked Rust `FileTree`.
pub(crate) trait RustShapes {
    /// Fills `expression-shape` rows directly from `input.tree`, reusing and releasing `shapes`.
    fn fill_tree(
        &self,
        input: TreeShapeInput<'_>,
        shapes: &mut ShapeTable,
        words: &mut Dictionary,
        rows: &mut impl Rows<ExpressionShapeRow>,
    );
}
