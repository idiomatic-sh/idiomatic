//! Bind borrowed language workers to the Rust provider's recorder.
use crate::{domain, inbound};
use ryo_language::{
    Elements, Instruments, Position, PreparedShapes, ShapeClass, ShapeClasses, ShapeExtent,
    ShapeIndex, ShapeKey, ShapeStep, ShapeWord, Shapes,
};
/// The language runtime constructs `WalkScratch` via `Default`.
/// Bind its reset operations at the same root that selects the table writer.
#[derive(Debug)]
pub(crate) struct ScratchReset {
    /// Clear retained element buffers.
    builders: ryo_language::BuildersService,
    /// Clear retained symbol storage.
    symbols: ryo_language::SymbolTableService,
    /// Clear retained semantic indexes.
    shapes: ryo_language::ShapesService,
}
impl Default for ScratchReset {
    fn default() -> Self {
        Self {
            builders: ryo_language::BuildersService,
            symbols: ryo_language::SymbolTableService,
            shapes: ryo_language::ShapesService,
        }
    }
}
impl inbound::use_cases::walk::use_case::ResetTables for ScratchReset {
    fn clear(&self, elements: &mut Elements, symbols: &mut ryo_language::Symbols) {
        use ryo_language::{Builders as _, SymbolTable as _};
        self.builders.clear_elements(elements);
        self.symbols.clear_symbols(symbols);
    }
    fn clear_model(&self, model: &mut domain::model::types::ReadIndexes) {
        use ryo_language::Shapes as _;
        self.shapes.clear_shapes(&mut model.shapes);
        model.line_starts.clear();
    }
}

/// Lend the selected table and expansion services on demand.
#[derive(Debug)]
pub(crate) struct HydrationWorker<I>(pub(crate) I);
impl<I: Instruments> inbound::use_cases::walk::use_case::Hydration for HydrationWorker<I> {
    type Reset = ScratchReset;
    fn table_builder<'a>(
        &self,
        elements: &'a mut Elements,
        symbols: &'a mut ryo_language::Symbols,
        source: ryo_language::ByteSlice<'a>,
    ) -> ryo_language::TableBuilder<'a> {
        ryo_language::author::concepts::builders::service::TableBuilderService::new(&self.0)
            .table_builder(elements, symbols, source)
    }
    fn marks(&self) -> impl ryo_language::ExpansionMarks {
        ryo_language::author::concepts::expansion_marks::service::ExpansionAdoptionService::new(
            &self.0,
        )
    }
}

/// The language shape operations borrow the recorder for each preparation pass.
#[derive(Debug)]
pub(crate) struct ShapeWorker<I>(pub(crate) I);
impl<I: Instruments> Shapes for ShapeWorker<I> {
    fn prepare_shapes<'a, Build>(
        &self,
        index: &'a ShapeIndex,
        elements: &Elements,
        extent: ShapeExtent,
        build: Build,
    ) -> PreparedShapes<'a>
    where
        Build: FnMut(Position, &mut ShapeKey<'_>) -> ShapeStep,
    {
        ryo_language::ShapePreparationService::new(&self.0)
            .prepare_shapes(index, elements, extent, build)
    }
    fn shape_class_at(&self, classes: &ShapeClasses<'_>, at: Position) -> ShapeClass {
        ryo_language::ShapesService.shape_class_at(classes, at)
    }
    fn child_class(&self, key: &ShapeKey<'_>, child: Position) -> ShapeClass {
        ryo_language::ShapesService.child_class(key, child)
    }
    fn push_shape_word(&self, key: &mut ShapeKey<'_>, word: ShapeWord) {
        ryo_language::ShapesService.push_shape_word(key, word);
    }
    fn clear_shapes(&self, index: &mut ShapeIndex) {
        ryo_language::ShapesService.clear_shapes(index);
    }
}
