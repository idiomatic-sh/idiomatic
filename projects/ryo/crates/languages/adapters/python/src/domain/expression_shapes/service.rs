//! Lazily intern bottom-up parsed expression keys; shapes formatting and runtime value equality are separate.
use super::interface::{ExpressionShapesProjectionServicePort, ExpressionShapesServicePort};
use super::types::{
    ExpressionShapeClasses, ExpressionShapeRowMatch, ExpressionShapesInputs, ShapeMember,
};
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{NodePosition, SyntaxFile};
use crate::domain::nodes::types::Category;
use crate::domain::syntax::types as syntax_types;
use ryo_language::CellWord;
use ryo_language::Element;
use ryo_language::ExpressionShapeRow;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::RowsServicePort as Rows;
use ryo_language::TableOrdinal;

/// Write rows with the syntax reader and recorder selected for this worker.
pub(super) struct ExpressionShapesService<I, Source, Out = ()> {
    /// Provider recorder.
    instruments: I,
    /// Dependencies of the worker or a reference to that worker for one request.
    shapes: Source,
    /// Row destination for one request.
    rows: Out,
}

impl<I: Instruments, N: NodeServicePort> ExpressionShapesService<I, ExpressionShapesInputs<N>> {
    /// Bind the node reader and recorder for this worker.
    pub(super) const fn new(nodes: N, instruments: I) -> Self {
        Self {
            instruments,
            shapes: ExpressionShapesInputs { nodes },
            rows: (),
        }
    }
}

impl<I: Instruments, N: NodeServicePort> ExpressionShapesServicePort
    for ExpressionShapesService<I, ExpressionShapesInputs<N>>
{
    fn shape_row(
        &self,
        file: &SyntaxFile<'_>,
        ShapeMember { id, class }: ShapeMember,
    ) -> ExpressionShapeRowMatch {
        let expression =
            Category::from(syntax_types::kind_of(Element::from((file.table, id)).kind))
                == Category::Expression;
        ExpressionShapeRowMatch::from(expression.then(|| ExpressionShapeRow {
            id: self.shapes.nodes.node_cell(file, id),
            shape: self.shapes.nodes.node_cell(file, class),
            file: file.file,
            span: self.shapes.nodes.span_at(file, id),
        }))
    }

    fn keyed_shape(
        &self,
        file: &SyntaxFile<'_>,
        key: CellWord,
        classes: ExpressionShapeClasses<'_>,
    ) -> ExpressionShapeRowMatch {
        let NodePosition::Present(id) = self.shapes.nodes.keyed_id(file.file, key) else {
            return ExpressionShapeRowMatch::NotExpression;
        };
        let NodePosition::Present(place) = self.shapes.nodes.place_of_id(file.tree, id) else {
            return ExpressionShapeRowMatch::NotExpression;
        };
        let Some(class) = classes
            .get(usize::from(self.shapes.nodes.index_of(place)))
            .copied()
            .flatten()
        else {
            return ExpressionShapeRowMatch::NotExpression;
        };
        self.shape_row(file, ShapeMember { id, class })
    }

    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Projection<'a, Out>
        = ExpressionShapesService<&'a I, &'a Self, &'a mut Out>
    where
        Self: 'a,
        Out: 'a;
}
impl<'a, Out, I: Instruments, Worker: ExpressionShapesServicePort<Recorder = I>>
    From<(&'a Worker, &'a mut Out)> for ExpressionShapesService<&'a I, &'a Worker, &'a mut Out>
{
    fn from((shapes, rows): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            shapes,
            rows,
            instruments: shapes.instruments(),
        }
    }
}
impl<I: Instruments, N: NodeServicePort, Out> ExpressionShapesProjectionServicePort<Out>
    for ExpressionShapesService<
        &I,
        &ExpressionShapesService<I, ExpressionShapesInputs<N>>,
        &mut Out,
    >
{
    fn expression_shape_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        classes: ExpressionShapeClasses<'_>,
    ) where
        Out: Rows<ExpressionShapeRow>,
    {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ExpressionShapeWriter.expression_shape_rows)
        )));
        for (place, class) in classes.iter().enumerate() {
            let id = self.shapes.shapes.nodes.table_id(
                syntax.tree.segments,
                Position::from(TableOrdinal::from_index(place).0),
            );
            if let Some(class) = *class
                && let ExpressionShapeRowMatch::Row(row) =
                    self.shapes.shape_row(syntax, ShapeMember { id, class })
            {
                self.rows.write(row);
            }
        }

        self.instruments.leave(mark, &[]);
    }
}
