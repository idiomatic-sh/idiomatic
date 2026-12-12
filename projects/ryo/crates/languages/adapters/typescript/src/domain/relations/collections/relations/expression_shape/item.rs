//! TypeScript `expression_shape` rows: each node under the file's root and the class of nodes structurally equal to it, from the
//! file's shapes. The root is the file, which no other node equals.

use crate::domain::expression_shapes::interface::ExpressionShapes as _;
use crate::domain::expression_shapes::service::ExpressionShapesService;
use crate::domain::expression_shapes::types::{KeyCompleteness, ShapeKeyBuffer};
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::model::interface::Model as _;
use crate::domain::model::service::ModelService;
use crate::domain::syntax::constants::SHAPES_INCOMPLETE;
use crate::domain::syntax::types::Leaf;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use ryo_language::{
    Count, KeyBatch, KeyBatchService, KeyBatches as _, KeyStep, Missing, Position, ReportText,
    TreeRead as _, TreeText as _,
};

/// Reads the `expression-shape` rows of one TypeScript file; a tree the parser could not read completely gives none.
pub(crate) struct ExpressionShapeItem;

// The engine fills `expression-shape` from the walked file: every row of the file, or none and the part it could not read.
ryo_language::fills! {
    ExpressionShapeItem => ryo_language::ExpressionShape, walk(TypeScriptWalk) |file, words, rows, kit| {
        /// One row of the relation.
        type Row = <ryo_language::ExpressionShape as ryo_language::RelationsItem>::Row;
        let file = &*file;
        if usize::from(file.table.syntax_error_count()) != 0 {
            rows.partial(ReportText::from(SHAPES_INCOMPLETE), Missing::Any);
            return;
        }
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        let mut shapes = file.model.shapes.borrow_mut();
        let shapes = &mut *shapes;
        // `FileTree` lays out all main-segment AST nodes densely in `0..node_count()` followed by
        // tokens in `node_count()..own_end()`. When no embedded segments exist (all TypeScript
        // files), sizing to `node_count()` avoids allocating or scanning token slots; if a tree
        // carries embedded segments (`own_end < element_count`), fall back to `element_count()`.
        let element_count = usize::from(file.table.element_count());
        let has_embedded = usize::try_from(u32::from(file.table.own_end())).unwrap_or(usize::MAX)
            != element_count;
        let count = if has_embedded {
            element_count
        } else {
            usize::from(file.table.node_count())
        };
        let result = KeyBatchService::new(kit).classify(
            &mut shapes.index, &mut shapes.classes, Count::from(count),
            |at,index,classes| {
                if SyntaxReadingService.is_token(file, at) == Leaf::Token {
                    return KeyStep::Skipped;
                }
                let mut sink = ShapeKeyBuffer {
                    index, classes,
                    completeness: KeyCompleteness::Whole,
                };
                let found = ExpressionShapesService.words(file, at, &mut words, &mut sink);
                if found.is_none() || sink.completeness != KeyCompleteness::Whole {
                    KeyStep::Refused
                } else {
                    KeyStep::Built
                }
            },
        );
        if result == KeyBatch::Partial {
            ModelService.release_shapes(shapes);
            rows.partial(ReportText::from(SHAPES_INCOMPLETE), Missing::Any);
            return;
        }
        let root = Position::from(0);
        for raw in 0..count {
            let expression = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
            if SyntaxReadingService.is_token(file, expression) == Leaf::Token || expression == root {
                continue;
            }
            let Some(ryo_language::StructuralKeySlot::Class(shape)) = shapes.classes.get(raw).copied() else {
                continue;
            };
            rows.write(Row {
                id: FileViewService.node_cell(file, expression),
                shape: FileViewService.node_cell(file, shape),
                file: file.file,
                span: FileViewService.span_at(file, expression),
            });
        }
        ModelService.release_shapes(shapes);
    }
}
