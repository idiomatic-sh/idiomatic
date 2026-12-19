//! Lazily populate a shape index for a syntax tree.
use crate::author::concepts::element_reads::types::Elements;
use crate::author::concepts::shapes::types::{PreparedShapes, ShapeExtent, ShapeIndex};
/// Classifies descendants before parents using the selected grammar.
pub trait ShapeClassesServicePort {
    /// Borrow completed representatives or report why they could not be computed.
    fn prepare_shapes<'a>(
        &mut self,
        index: &'a ShapeIndex,
        elements: &Elements,
        extent: ShapeExtent,
    ) -> PreparedShapes<'a>;
}
