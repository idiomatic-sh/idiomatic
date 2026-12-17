//! Prepare and project structural classes for one file.
use super::interface::RustShapesServicePort;
use crate::domain::model::types::ReadIndexes;

use ryo_language::Instruments;

use ryo_language::PointName;
use ryo_language::Position;

use ryo_language::author::concepts::element_reads::types::Tree;

use ryo_language::author::concepts::shapes::interface::ShapesServicePort;
use ryo_language::author::concepts::shapes::types::PreparedShapes;
use ryo_language::author::concepts::shapes::types::ShapeClass;
use ryo_language::author::concepts::shapes::types::ShapeClasses;

use ryo_language::author::concepts::symbol_table::types::Symbols;

/// Retain worker-specific key construction and class lookup.
pub(super) struct RustShapesService<I, S, F> {
    /// Worker recorder.
    instruments: I,
    /// Lookup of encoded classes.
    shapes: S,
    /// Selected structural classification session.
    prepare: F,
}
impl<I: Instruments, S, F> RustShapesService<I, S, F> {
    /// Bind a typed classification session to the worker.
    pub(super) const fn new(instruments: I, shapes: S, prepare: F) -> Self {
        Self {
            instruments,
            shapes,
            prepare,
        }
    }
}
impl<
    I: Instruments,
    S: ShapesServicePort,
    F: for<'a> Fn(&Tree<'_>, &'a ReadIndexes, &mut Symbols) -> PreparedShapes<'a>,
> RustShapesServicePort for RustShapesService<I, S, F>
{
    fn prepare<'a>(
        &self,
        tree: &Tree<'_>,
        indexes: &'a ReadIndexes,
        symbols: &mut Symbols,
    ) -> PreparedShapes<'a> {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RustShapesService.prepare)
        )));
        let classes = (self.prepare)(tree, indexes, symbols);
        self.instruments.leave(mark, &[]);
        classes
    }

    fn class_at(&self, classes: &ShapeClasses<'_>, at: Position) -> ShapeClass {
        self.shapes.shape_class_at(classes, at)
    }
}
