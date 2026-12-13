//! Lazily intern bottom-up parsed expression keys; source formatting and runtime value equality are separate.
//! Writer point names stay stable for replay across changes to service ownership.
use super::interface::ExpressionShapes;
use crate::domain::node_projection::types::SyntaxFile;
use crate::domain::nodes::types::Category;
use crate::domain::syntax::interface::Syntax;
use crate::domain::tokens::types::Token;
use ryo_language::TreeRead as _;

/// The `expression_shapes` concept's implementation.
#[derive(Debug)]
pub(crate) struct ExpressionShapesService<I, N, S> {
    /// Classify syntax using the selected grammar.
    syntax: S,
    /// Typed syntax projections.
    nodes: N,
    /// Recording kit selected at the provider root.
    instruments: I,
}
impl<I: ryo_language::Instruments, N, S: Syntax> ExpressionShapesService<I, N, S> {
    /// Bind the worker and its projections at link time.
    pub(crate) const fn new(nodes: N, syntax: S, instruments: I) -> Self {
        Self {
            syntax,
            nodes,
            instruments,
        }
    }
}
impl<
    S: Syntax,
    I: ryo_language::Instruments,
    N: crate::domain::node_projection::interface::NodeRows
        + crate::domain::node_projection::interface::NodeIdentity,
> ExpressionShapes for ExpressionShapesService<I, N, S>
{
    fn shape_row(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: ryo_language::Position,
        class: ryo_language::Position,
    ) -> Option<ryo_language::ExpressionShapeRow> {
        let expression = self.syntax.category_of(file.table.kind_of(id)) == Category::Expression;
        expression.then(|| ryo_language::ExpressionShapeRow {
            id: self.nodes.node_cell(file, id),
            shape: self.nodes.node_cell(file, class),
            file: file.file,
            span: self.nodes.span_at(file, id),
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

impl<
    S: Syntax,
    I: ryo_language::Instruments,
    N: crate::domain::node_projection::interface::NodeRows
        + crate::domain::node_projection::interface::NodeIdentity,
> super::interface::WriteExpressionShapes for ExpressionShapesService<I, N, S>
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
