//! Lazily intern bottom-up parsed expression keys; source formatting and runtime value equality are separate.
use super::interface::ExpressionShapes;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use crate::domain::nodes::types::Category;
use crate::domain::syntax::service::{category_of, kind_of};
use crate::domain::tokens::types::Token;
use ryo_language::TreeRead as _;

/// The `expression_shapes` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ExpressionShapesService;

impl ExpressionShapes for ExpressionShapesService {
    fn significant(&self, token: Token) -> Option<Token> {
        matches!(
            token,
            Token::Name
                | Token::Plus
                | Token::Minus
                | Token::Star
                | Token::Slash
                | Token::Vbar
                | Token::Amper
                | Token::Less
                | Token::Greater
                | Token::Percent
                | Token::Eqequal
                | Token::Notequal
                | Token::Lessequal
                | Token::Greaterequal
                | Token::Tilde
                | Token::Circumflex
                | Token::Leftshift
                | Token::Rightshift
                | Token::Doublestar
                | Token::Doubleslash
                | Token::At
                | Token::Ellipsis
        )
        .then_some(token)
    }
}

/// Write rows with the syntax reader and recorder selected for this worker.
pub(super) struct ExpressionShapeWriter<I, N> {
    /// Worker recorder.
    pub(super) instruments: I,
    /// Syntax reader selected at composition.
    pub(super) nodes: N,
}

impl<I: ryo_language::Instruments, N: NodeServicePort> super::interface::ExpressionShapesServicePort
    for ExpressionShapeWriter<I, N>
{
    fn shape_row(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: ryo_language::Position,
        class: ryo_language::Position,
    ) -> Option<ryo_language::ExpressionShapeRow> {
        let expression = category_of(kind_of(file.table.kind_of(id))) == Category::Expression;
        expression.then(|| ryo_language::ExpressionShapeRow {
            id: self.nodes.node_cell(file, id),
            shape: self.nodes.node_cell(file, class),
            file: file.file,
            span: self.nodes.span_at(file, id),
        })
    }

    fn keyed_shape(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        key: ryo_language::CellWord,
        classes: &[Option<ryo_language::Position>],
    ) -> Option<ryo_language::ExpressionShapeRow> {
        let id = self.nodes.keyed_id(file.file, key)?;
        let place = self.nodes.place_of_id(file.tree, id)?;
        let class = classes
            .get(usize::from(self.nodes.index_of(place)))
            .copied()
            .flatten()?;
        self.shape_row(file, id, class)
    }

    fn expression_shape_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        classes: &[Option<ryo_language::Position>],
        rows: &mut impl ryo_language::Rows<ryo_language::ExpressionShapeRow>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ExpressionShapeWriter.expression_shape_rows)
            )));
        for (place, class) in classes.iter().enumerate() {
            let id = self.nodes.table_id(
                syntax.tree.segments,
                ryo_language::Position::from(u32::try_from(place).unwrap_or(u32::MAX)),
            );
            if let Some(row) = class.and_then(|class| self.shape_row(syntax, id, class)) {
                rows.write(row);
            }
        }

        self.instruments.leave(mark, &[]);
    }
}
