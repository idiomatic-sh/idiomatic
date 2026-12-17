//! Read lazily interned structural classes; never emit unknown classes that could compare equal.
use crate::domain::expression_shapes::constants::{INCOMPLETE, STORAGE_REFUSED};
use crate::domain::expression_shapes::interface::{
    ExpressionShapesProjectionServicePort as _, ExpressionShapesServicePort,
};
use crate::domain::model::types::KeyTableState;

use crate::domain::model_view::types::PartState;

use crate::domain::model_view::types::PythonFile;
use crate::domain::shape_facts::interface::ShapeFactsServicePort;
use crate::domain::shape_facts::types::ShapeBuild;
use ryo_language::Dictionary;
use ryo_language::ExpressionShape;
use ryo_language::Missing;
use ryo_language::ReportText;
use ryo_language::author::types::SyntaxCompleteness;

/// One class per original Python expression occurrence.
pub(super) struct ExpressionShapeItem<I, W, Voc> {
    /// Worker-selected facts operations.
    facts: Voc,
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-selected writer.
    writer: W,
}

impl<Voc: ShapeFactsServicePort, I, W> ExpressionShapeItem<I, W, Voc> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(facts: Voc, instruments: I, writer: W) -> Self {
        Self {
            facts,
            instruments,
            writer,
        }
    }
    /// Finds the shapes of the file's nodes, when no fill of the file has yet: a shape's class is named by a member of it, so the
    /// shapes are found whole, once, by the first fill that asks, whole or by key.
    fn shaped(&self, file: &mut PythonFile<'_>, words: &mut Dictionary) {
        if file.analysed.shapes == PartState::Pending {
            let index = &mut file.buffers.shapes;
            self.facts.shapes(
                &file.syntax,
                &mut ShapeBuild {
                    index,
                    words,
                    text: &mut file.buffers.text,
                },
            );
            file.analysed.shapes = PartState::Ready;
        }
    }
}
// The engine fills `expression-shape` from the walked file: every row of the file, or the row of one expression, read from the
// class the file's shapes give it.
ryo_language::fills! {
    ExpressionShapeItem<I, W: ExpressionShapesServicePort, Voc: ShapeFactsServicePort> => ExpressionShape, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            if file.syntax.completeness.syntax == SyntaxCompleteness::Incomplete {
                rows.partial(ReportText::from(INCOMPLETE), Missing::Any);
                return;
            }
            owner.shaped(file, words);
            if file.buffers.shapes.state == KeyTableState::Partial {
                rows.partial(ReportText::from(STORAGE_REFUSED), Missing::Any);
                return;
            }
            W::Projection::from((&owner.writer,&mut *rows)).expression_shape_rows(&file.syntax, &file.buffers.shapes.classes);
        }
        key(ryo_language::Column::ExpressionShape(ryo_language::ExpressionShapeColumn::Id)) |file, words, key, rows, owner| {
            if file.syntax.completeness.syntax == SyntaxCompleteness::Incomplete {
                rows.partial(ReportText::from(INCOMPLETE), Missing::Any);
                return;
            }
            owner.shaped(file, words);
            if file.buffers.shapes.state == KeyTableState::Partial {
                rows.partial(ReportText::from(STORAGE_REFUSED), Missing::Any);
                return;
            }
            if let Some(row) = owner.writer.keyed_shape(&file.syntax, key, &file.buffers.shapes.classes) {
                rows.write(row);
            }
        }
}
