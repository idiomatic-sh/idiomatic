//! Read lazily interned structural classes; never emit unknown classes that could compare equal.
use crate::domain::expression_shapes::constants::STORAGE_REFUSED;
use crate::domain::model::types::KeyTableState;
use crate::domain::model_view::types::PartState;

use crate::domain::model_view::types::PythonWalk;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;
use crate::domain::relations::types::PythonFile;
use crate::domain::shape_facts::interface::ShapeFacts as _;

use crate::domain::node::types::SyntaxFile;

use crate::domain::shape_facts::types::ShapeBuild;
use crate::domain::syntax::service::{category_of, kind_of};
use crate::domain::{expression_shapes::constants::INCOMPLETE, nodes::types::Category};
use ryo_language::TreeRead as _;
/// One class per original Python expression occurrence.
pub(crate) struct ExpressionShapeItem<I>(core::marker::PhantomData<I>);

/// Whether the parser read the whole file, so that its shapes can be told; when it did not, the relation is said read only in
/// part.
fn told_whole(
    file: &PythonFile<'_, impl ryo_language::Instruments>,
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
    file: &mut PythonFile<'_, impl ryo_language::Instruments>,
    words: &mut ryo_language::Dictionary,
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

/// The row of the expression `id`, whose shape's class is named by `class`; none for a node that is no expression.
fn shape_row(
    file: &SyntaxFile<'_>,
    id: ryo_language::Position,
    class: ryo_language::Position,
) -> Option<ryo_language::ExpressionShapeRow> {
    let expression = category_of(kind_of(file.table.kind_of(id))) == Category::Expression;
    expression.then(|| ryo_language::ExpressionShapeRow {
        id: NodeService.node_cell(file, id),
        shape: NodeService.node_cell(file, class),
        file: file.file,
        span: NodeService.span_at(file, id),
    })
}

// The engine fills `expression-shape` from the walked file: every row of the file, or the row of one expression, read from the
// class the file's shapes give it.
ryo_language::fills! {
    ExpressionShapeItem<I> => ryo_language::ExpressionShape, walk(PythonWalk<I>) |file, words, rows| {
        if told_whole(file, rows) == ryo_language::SyntaxCompleteness::Incomplete {
            return;
        }
        shaped(file, words);
        if file.buffers.shapes.state == KeyTableState::Partial {
            rows.partial(ryo_language::ReportText::from(STORAGE_REFUSED), ryo_language::Missing::Any);
            return;
        }
        let classes = file.buffers.shapes.classes.iter();
        for (place, class) in classes.enumerate() {
            let id = NodeService.table_id(file.syntax.tree.segments, ryo_language::Position::from(u32::try_from(place).unwrap_or(u32::MAX)));
            if let Some(row) = class.and_then(|class| shape_row(&file.syntax, id, class)) {
                rows.write(row);
            }
        }
    }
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
            shape_row(&file.syntax, id, class)
        });
        if let Some(row) = found {
            rows.write(row);
        }
    }
}
