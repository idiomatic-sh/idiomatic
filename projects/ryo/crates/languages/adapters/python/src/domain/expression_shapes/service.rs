//! Lazily intern bottom-up parsed expression keys; source formatting and runtime value equality are separate.
use super::interface::ExpressionShapes;
use crate::domain::node::interface::NodeIdentity as _;
use crate::domain::node::interface::NodeRows as _;
use crate::domain::node::service::NodeService;
use crate::domain::node::types::SyntaxFile;
use crate::domain::nodes::types::Category;
use crate::domain::syntax::service::{category_of, kind_of};
use crate::domain::tokens::types::Token;
use ryo_language::TreeRead as _;

/// The `expression_shapes` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ExpressionShapesService;

impl ExpressionShapes for ExpressionShapesService {
    type Writer<'i, I: ryo_language::Instruments + 'i> = super::types::ExpressionShapeWriter<'i, I>;

    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments,
    {
        super::types::ExpressionShapeWriter { instruments }
    }

    fn shape_row(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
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

impl<I: ryo_language::Instruments> super::interface::WriteExpressionShapes
    for super::types::ExpressionShapeWriter<'_, I>
{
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
            let id = NodeService.table_id(
                syntax.tree.segments,
                ryo_language::Position::from(u32::try_from(place).unwrap_or(u32::MAX)),
            );
            if let Some(row) =
                class.and_then(|class| ExpressionShapesService.shape_row(syntax, id, class))
            {
                rows.write(row);
            }
        }

        self.instruments.leave(mark, &[]);
    }
}
