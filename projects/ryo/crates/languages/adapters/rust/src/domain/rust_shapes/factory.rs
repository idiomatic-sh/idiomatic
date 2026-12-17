//! Select per-file classification and class lookup.
use super::interface::RustShapesServicePort;
use super::service::RustShapesService;
use crate::domain::model::types::ReadIndexes;

use ryo_language::Instruments;

use ryo_language::author::concepts::element_reads::types::Tree;

use ryo_language::author::concepts::shapes::interface::ShapesServicePort;
use ryo_language::author::concepts::shapes::types::PreparedShapes;

use ryo_language::author::concepts::symbol_table::types::Symbols;

/// Retain the classification policy on the selected worker.
pub(crate) fn new(
    instruments: impl Instruments,
    shapes: impl ShapesServicePort + Send + Sync,
    prepare: impl for<'a> Fn(&Tree<'_>, &'a ReadIndexes, &mut Symbols) -> PreparedShapes<'a>
    + Send
    + Sync,
) -> impl RustShapesServicePort + Send + Sync {
    RustShapesService::new(instruments, shapes, prepare)
}
