//! Read lazily interned structural classes; never emit unknown classes that could compare equal.
use crate::domain::expression_shapes::constants::{INCOMPLETE, STORAGE_REFUSED};
use crate::domain::expression_shapes::interface::ExpressionShapesServicePort;
use crate::domain::model::types::KeyTableState;
use crate::domain::model_view::interface::BuildModel;
use crate::domain::model_view::types::PartState;
use crate::domain::relations::types::PythonFile;
use crate::domain::shape_facts::interface::ShapeFacts;
use crate::domain::shape_facts::types::ShapeBuild;
use crate::types::IndexedFile;
use ryo_language::{
    Dictionary, ExpressionShape, ExpressionShapeRow, FillItem, Instruments, KeyedFillItem, Missing,
    ReportText, Rows, SyntaxCompleteness,
};

/// One class per original Python expression occurrence.
pub(super) struct ExpressionShapeItem<I, W, Voc> {
    /// Worker-selected facts operations.
    facts: Voc,
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-selected writer.
    writer: W,
}

/// Whether the parser read the whole file, so that its shapes can be told; when it did not, the relation is said read only in
/// part.
fn told_whole(
    file: &PythonFile<'_, impl BuildModel>,
    rows: &mut impl Rows<ExpressionShapeRow>,
) -> SyntaxCompleteness {
    let whole = file.syntax.completeness.syntax;
    if whole == SyntaxCompleteness::Incomplete {
        rows.partial(ReportText::from(INCOMPLETE), Missing::Any);
    }
    whole
}

impl<Voc: ShapeFacts + Send + Sync + 'static, I, W> ExpressionShapeItem<I, W, Voc> {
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
    fn shaped(&self, file: &mut PythonFile<'_, impl BuildModel>, words: &mut Dictionary) {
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
impl<Voc: ShapeFacts + Send + Sync + 'static, I: Instruments, W: ExpressionShapesServicePort>
    FillItem for ExpressionShapeItem<I, W, Voc>
{
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ExpressionShape;

    ryo_language::fills! {
        method ExpressionShapeItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary,
            rows: &mut impl Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            if told_whole(file, rows) == SyntaxCompleteness::Incomplete {
                return;
            }
            self.shaped(file, words);
            if file.buffers.shapes.state == KeyTableState::Partial {
                rows.partial(ReportText::from(STORAGE_REFUSED), Missing::Any);
                return;
            }
            self.writer.expression_shape_rows(&file.syntax, &file.buffers.shapes.classes, rows);
        }
    }
}

impl<Voc: ShapeFacts + Send + Sync + 'static, I: Instruments, W: ExpressionShapesServicePort>
    KeyedFillItem for ExpressionShapeItem<I, W, Voc>
{
    ryo_language::fills! {
        method ExpressionShapeItem, self, kit = &self.instruments;
        keys(ExpressionShape);
        key(ryo_language::Column::ExpressionShape(ryo_language::ExpressionShapeColumn::Id)) |file, words, key, rows| {
            if told_whole(file, rows) == SyntaxCompleteness::Incomplete {
                return;
            }
            self.shaped(file, words);
            if file.buffers.shapes.state == KeyTableState::Partial {
                rows.partial(ReportText::from(STORAGE_REFUSED), Missing::Any);
                return;
            }
            if let Some(row) = self.writer.keyed_shape(&file.syntax, key, &file.buffers.shapes.classes) {
                rows.write(row);
            }
        }
    }
}
