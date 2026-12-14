//! Read lazily interned structural classes; never emit unknown classes that could compare equal.
use crate::domain::expression_shapes::constants::STORAGE_REFUSED;
use crate::domain::model::types::KeyTableState;
use crate::domain::model_view::types::PartState;

use crate::domain::expression_shapes::interface::{
    ExpressionShapes as _, WriteExpressionShapes as _,
};
use crate::domain::expression_shapes::service::ExpressionShapesService;
use crate::domain::node::interface::NodeIndexServicePort as _;
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::service::NodeService;
use crate::domain::relations::types::PythonFile;
use crate::domain::shape_facts::interface::ShapeFacts as _;
use crate::types::IndexedFile;

use crate::domain::expression_shapes::constants::INCOMPLETE;
use crate::domain::shape_facts::types::ShapeBuild;
/// One class per original Python expression occurrence.
pub(super) struct ExpressionShapeItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> ExpressionShapeItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// Whether the parser read the whole file, so that its shapes can be told; when it did not, the relation is said read only in
/// part.
fn told_whole(
    file: &PythonFile<
        '_,
        impl ryo_language::Instruments,
        impl crate::domain::model_view::interface::BuildModel,
        impl crate::domain::node::interface::NodeServicePort,
    >,
    rows: &mut impl ryo_language::Rows<ryo_language::ExpressionShapeRow>,
) -> ryo_language::SyntaxCompleteness {
    let whole = file.syntax.completeness.syntax;
    if whole == ryo_language::SyntaxCompleteness::Incomplete {
        rows.partial(
            ryo_language::ReportText::from(INCOMPLETE),
            ryo_language::Missing::Any,
        );
    }
    whole
}

/// Finds the shapes of the file's nodes, when no fill of the file has yet: a shape's class is named by a member of it, so the
/// shapes are found whole, once, by the first fill that asks, whole or by key.
fn shaped(
    file: &mut PythonFile<
        '_,
        impl ryo_language::Instruments,
        impl crate::domain::model_view::interface::BuildModel,
        impl crate::domain::node::interface::NodeServicePort,
    >,
    words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
) {
    if file.analysed.shapes == PartState::Pending {
        let index = &mut file.buffers.shapes;
        file.shapes.shapes(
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

// The engine fills `expression-shape` from the walked file: every row of the file, or the row of one expression, read from the
// class the file's shapes give it.
impl<I: ryo_language::Instruments> ryo_language::FillItem for ExpressionShapeItem<I> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::ExpressionShape;

    ryo_language::fills! {
        method ExpressionShapeItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            if told_whole(file, rows) == ryo_language::SyntaxCompleteness::Incomplete {
                return;
            }
            shaped(file, words);
            if file.buffers.shapes.state == KeyTableState::Partial {
                rows.partial(ryo_language::ReportText::from(STORAGE_REFUSED), ryo_language::Missing::Any);
                return;
            }
            ExpressionShapesService.writer(kit).expression_shape_rows(&file.syntax, &file.buffers.shapes.classes, rows);
        }
    }
}

impl<I: ryo_language::Instruments> ryo_language::KeyedFillItem for ExpressionShapeItem<I> {
    ryo_language::fills! {
        method ExpressionShapeItem, self, kit = &self.instruments;
        keys(ryo_language::ExpressionShape);
        key(ryo_language::Column::ExpressionShape(ryo_language::ExpressionShapeColumn::Id)) |file, words, key, rows| {
            if told_whole(file, rows) == ryo_language::SyntaxCompleteness::Incomplete {
                return;
            }
            shaped(file, words);
            if file.buffers.shapes.state == KeyTableState::Partial {
                rows.partial(ryo_language::ReportText::from(STORAGE_REFUSED), ryo_language::Missing::Any);
                return;
            }
            let found = NodeService.keyed_id(file.syntax.file, key).and_then(|id| {
                let place = NodeService.place_of_id(file.syntax.tree, id)?;
                let class = file.buffers.shapes.classes.get(usize::from(NodeService.index_of(place))).copied().flatten()?;
                ExpressionShapesService.shape_row(&file.syntax, id, class)
            });
            if let Some(row) = found {
                rows.write(row);
            }
        }
    }
}
