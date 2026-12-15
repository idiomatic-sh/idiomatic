//! Lazily intern bottom-up parsed expression keys; source formatting and runtime value equality are separate.
use super::interface::ExpressionShapesServicePort;
use super::types::ShapeMember;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use crate::domain::nodes::types::Category;
use crate::domain::syntax::{service as syntax, types as syntax_types};
use ryo_language::{CellWord, Element, ExpressionShapeRow, Instruments, PointName, Position, Rows};

/// Write rows with the syntax reader and recorder selected for this worker.
pub(super) struct ExpressionShapesService<I, N> {
    /// Worker recorder.
    instruments: I,
    /// Syntax reader selected at composition.
    nodes: N,
}

impl<I: Instruments, N: NodeServicePort> ExpressionShapesService<I, N> {
    /// Bind the node reader and recorder for this worker.
    pub(super) const fn new(nodes: N, instruments: I) -> Self {
        Self { instruments, nodes }
    }
}

impl<I: Instruments, N: NodeServicePort> ExpressionShapesServicePort
    for ExpressionShapesService<I, N>
{
    fn shape_row(
        &self,
        file: &SyntaxFile<'_>,
        ShapeMember { id, class }: ShapeMember,
    ) -> Option<ExpressionShapeRow> {
        let expression =
            syntax::category_of(syntax_types::kind_of(Element::from((file.table, id)).kind))
                == Category::Expression;
        expression.then(|| ExpressionShapeRow {
            id: self.nodes.node_cell(file, id),
            shape: self.nodes.node_cell(file, class),
            file: file.file,
            span: self.nodes.span_at(file, id),
        })
    }

    fn keyed_shape(
        &self,
        file: &SyntaxFile<'_>,
        key: CellWord,
        classes: &[Option<Position>],
    ) -> Option<ExpressionShapeRow> {
        let id = self.nodes.keyed_id(file.file, key)?;
        let place = self.nodes.place_of_id(file.tree, id)?;
        let class = classes
            .get(usize::from(self.nodes.index_of(place)))
            .copied()
            .flatten()?;
        self.shape_row(file, ShapeMember { id, class })
    }

    fn expression_shape_rows(
        &self,
        syntax: &SyntaxFile<'_>,
        classes: &[Option<Position>],
        rows: &mut impl Rows<ExpressionShapeRow>,
    ) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ExpressionShapeWriter.expression_shape_rows)
        )));
        for (place, class) in classes.iter().enumerate() {
            let id = self.nodes.table_id(
                syntax.tree.segments,
                Position::from(u32::try_from(place).unwrap_or(u32::MAX)),
            );
            if let Some(row) =
                class.and_then(|class| self.shape_row(syntax, ShapeMember { id, class }))
            {
                rows.write(row);
            }
        }

        self.instruments.leave(mark, &[]);
    }
}
