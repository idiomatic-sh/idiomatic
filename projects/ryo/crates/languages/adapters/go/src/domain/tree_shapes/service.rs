//! Implementation of `Shapes`: walks a concrete Go syntax tree and extracts `go/ast` pieces.

use super::interface::TreeShapes;
use super::types::{Descent, ShapeVisit, Silence};
use crate::domain::declarations::interface::Declarations;
use crate::domain::declarations::types::Grouping;
use crate::domain::expressions::interface::Expressions;
use crate::domain::expressions::types::Conversion;
use crate::domain::grammar::interface::Grammar;
use crate::domain::grammar::types::{ByteIndex, Concrete, GrammarForm, Index, NodePresence};
use crate::domain::nodes::types::Node;
use crate::domain::pieces::interface::Pieces;
use crate::domain::pieces::types::AstPieces;
use crate::domain::statements::interface::Statements;
use crate::domain::tokens::constants::LINE_COMMENT;
use crate::domain::tokens::types::Token;

/// File-level Go syntax discovery.
#[derive(Debug)]
pub(crate) struct TreeShapesService<I, G, P, D, E, S> {
    /// Instruments selected at provider construction.
    instruments: I,
    /// Navigate the concrete grammar.
    grammar: G,
    /// Record syntax nodes and tokens.
    pieces: P,
    /// Project declaration and parameter shapes.
    declarations: D,
    /// Project expression and type shapes.
    expressions: E,
    /// Project statement shapes.
    statements: S,
}

impl<
    I: ryo_language::Instruments,
    G: Grammar,
    P: Pieces,
    D: Declarations,
    E: Expressions,
    S: Statements,
> TreeShapesService<I, G, P, D, E, S>
{
    /// Bind the projection to the worker's instruments and syntax collaborators.
    pub(crate) const fn new(
        instruments: I,
        grammar: G,
        pieces: P,
        declarations: D,
        expressions: E,
        statements: S,
    ) -> Self {
        Self {
            instruments,
            grammar,
            pieces,
            declarations,
            expressions,
            statements,
        }
    }
    /// Finds the token of a comment: the comment without the carriage return that ends a line comment on a file with Windows line ends.
    fn comment(
        &self,
        tree: &Concrete<'_>,
        pieces: &mut AstPieces,
        at: Index,
        from: ByteIndex,
        to: ByteIndex,
    ) {
        let text = self.grammar.written(tree, at).0;
        let end = if text.starts_with(LINE_COMMENT) && text.ends_with('\r') {
            ByteIndex(to.0.saturating_sub(1))
        } else {
            to
        };
        self.pieces.token(pieces, Token::Comment, from, end);
    }

    /// Finds a node over the same bytes, a `CaseClause` being a `CommClause` in a `select`, as the other clauses of it are.
    fn same(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index, kind: Node) -> Descent {
        if kind == Node::StarExpr && pieces.consumed.contains(&at) {
            return Descent::Below;
        }
        let kind = if kind == Node::CaseClause
            && self.grammar.parent_form(tree, at) == Some(GrammarForm::Select)
        {
            Node::CommClause
        } else {
            kind
        };
        self.pieces.node(
            pieces,
            kind,
            self.grammar.raw(tree, at).start,
            self.grammar.ending(tree, at),
        );
        Descent::Below
    }
}

impl<
    I: ryo_language::Instruments,
    G: Grammar,
    P: Pieces,
    D: Declarations,
    E: Expressions,
    S: Statements,
> TreeShapes for TreeShapesService<I, G, P, D, E, S>
{
    fn build(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index, form: GrammarForm) {
        match form {
            GrammarForm::Function | GrammarForm::Method => {
                self.declarations.function(tree, pieces, at);
            }
            GrammarForm::Closure => self.declarations.closure(tree, pieces, at),
            GrammarForm::Signature => self.declarations.signature(tree, pieces, at),
            GrammarForm::MethodElement => self.declarations.method_element(tree, pieces, at),
            GrammarForm::Union => self.expressions.union(tree, pieces, at),
            GrammarForm::GenericType => self.expressions.generic_type(tree, pieces, at),
            GrammarForm::Instantiation => self.expressions.instantiation(tree, pieces, at),
            GrammarForm::Call => self.expressions.call(tree, pieces, at, Conversion::Call),
            GrammarForm::Conversion => self.expressions.call(tree, pieces, at, Conversion::Written),
            GrammarForm::Unary => self.expressions.unary(tree, pieces, at),
            GrammarForm::Interface => self.expressions.interface(tree, pieces, at),
            GrammarForm::FieldDeclaration => self.expressions.field_declaration(tree, pieces, at),
            GrammarForm::Variadic => self.expressions.variadic_parameter(tree, pieces, at),
            GrammarForm::ImplicitArray => self.expressions.implicit_array(tree, pieces, at),
            GrammarForm::Elements => self.expressions.elements(tree, pieces, at),
            GrammarForm::Declaration | GrammarForm::Import => {
                self.declarations.declaration(tree, pieces, at);
            }
            GrammarForm::Switch => self.statements.clauses(tree, pieces, Node::SwitchStmt, at),
            GrammarForm::Select => self.statements.clauses(tree, pieces, Node::SelectStmt, at),
            GrammarForm::TypeSwitch => self.statements.type_switch(tree, pieces, at),
            GrammarForm::Loop => self.statements.repetition(tree, pieces, at),
            GrammarForm::Receive => self.statements.receive(tree, pieces, at),
            GrammarForm::Labeled => self.statements.labeled(tree, pieces, at),
            GrammarForm::Branch(jump) => self.statements.branch(tree, pieces, at, jump),
            GrammarForm::Source
            | GrammarForm::Broken
            | GrammarForm::Comment
            | GrammarForm::Name
            | GrammarForm::TypeName
            | GrammarForm::Dot
            | GrammarForm::Literal(_)
            | GrammarForm::Text
            | GrammarForm::Transparent
            | GrammarForm::StatementList
            | GrammarForm::RangeClause
            | GrammarForm::Inside
            | GrammarForm::Spelled(_)
            | GrammarForm::Unspelled
            | GrammarForm::Node(_)
            | GrammarForm::Parameters
            | GrammarForm::Unknown => {}
        }
    }

    /// Finds the nodes and tokens of the node at `at`, and says whether to go on below it.
    fn find_at(
        &self,
        tree: &Concrete<'_>,
        pieces: &mut AstPieces,
        at: Index,
        silence: Silence,
    ) -> Descent {
        let this = self.grammar.raw(tree, at);
        if this.presence == NodePresence::Missing {
            return Descent::Stop;
        }
        let (from, to) = (this.start, self.grammar.ending(tree, at));
        match this.form {
            GrammarForm::Spelled(kind) => {
                if this.end > this.start {
                    self.pieces.token(pieces, kind, this.start, this.end);
                }
                Descent::Stop
            }
            GrammarForm::Unspelled => {
                if this.end > this.start {
                    self.pieces
                        .token(pieces, Token::Illegal, this.start, this.end);
                }
                Descent::Stop
            }
            GrammarForm::Inside => Descent::Stop,
            GrammarForm::Comment => {
                self.comment(tree, pieces, at, from, to);
                Descent::Stop
            }
            GrammarForm::Name | GrammarForm::TypeName => {
                self.pieces.node(pieces, Node::Ident, from, to);
                self.pieces.token(pieces, Token::Ident, from, to);
                Descent::Stop
            }
            GrammarForm::Dot => {
                self.pieces.node(pieces, Node::Ident, from, to);
                self.pieces.token(pieces, Token::Period, from, to);
                Descent::Stop
            }
            GrammarForm::Literal(kind) => {
                self.pieces.node(pieces, Node::BasicLit, from, to);
                self.pieces.token(pieces, kind, from, to);
                Descent::Stop
            }
            GrammarForm::Text => {
                // Preserve source spelling in syntax rows. Readers needing the literal value
                // decode it on demand from this span with syntax::decoded_at.
                self.pieces.node(pieces, Node::BasicLit, from, to);
                self.pieces.token(pieces, Token::String, from, to);
                Descent::Stop
            }
            GrammarForm::Source
            | GrammarForm::Transparent
            | GrammarForm::StatementList
            | GrammarForm::RangeClause => Descent::Below,
            GrammarForm::Broken | GrammarForm::Unknown => {
                if usize::from(self.grammar.child_count(tree, at)) == 0 && to > from {
                    self.pieces.token(pieces, Token::Illegal, from, to);
                    Descent::Stop
                } else {
                    Descent::Below
                }
            }
            GrammarForm::Node(Node::Field) | GrammarForm::Variadic if silence == Silence::Quiet => {
                Descent::Below
            }
            GrammarForm::Node(kind) => self.same(tree, pieces, at, kind),
            GrammarForm::Parameters => {
                self.pieces.node(pieces, Node::FieldList, from, to);
                match self.declarations.fields(tree, pieces, at) {
                    Grouping::Grouped => Descent::Fieldless,
                    Grouping::Ungrouped => Descent::Below,
                }
            }
            built @ (GrammarForm::Function
            | GrammarForm::Method
            | GrammarForm::Closure
            | GrammarForm::Signature
            | GrammarForm::MethodElement
            | GrammarForm::Union
            | GrammarForm::GenericType
            | GrammarForm::Instantiation
            | GrammarForm::Call
            | GrammarForm::Conversion
            | GrammarForm::Unary
            | GrammarForm::Interface
            | GrammarForm::FieldDeclaration
            | GrammarForm::Variadic
            | GrammarForm::ImplicitArray
            | GrammarForm::Elements
            | GrammarForm::Declaration
            | GrammarForm::Import
            | GrammarForm::Switch
            | GrammarForm::Select
            | GrammarForm::TypeSwitch
            | GrammarForm::Loop
            | GrammarForm::Receive
            | GrammarForm::Labeled
            | GrammarForm::Branch(_)) => {
                self.build(tree, pieces, at, built);
                Descent::Below
            }
        }
    }

    fn find_into(
        &self,
        tree: &Concrete<'_>,
        pieces: &mut AstPieces,
        pending: &mut Vec<ShapeVisit>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(TreeShapesService.find_into)
            )));
        pending.clear();
        pending.push(ShapeVisit {
            at: Index(0),
            silence: Silence::Speaks,
        });
        while let Some(visit) = pending.pop() {
            let silence = match self.find_at(tree, pieces, visit.at, visit.silence) {
                Descent::Stop => continue,
                Descent::Below => Silence::Speaks,
                Descent::Fieldless => Silence::Quiet,
            };
            for child in self.grammar.children_back(tree, visit.at) {
                pending.push(ShapeVisit { at: child, silence });
            }
        }
        self.instruments.leave(mark, &[]);
    }

    #[cfg(test)]
    fn find(&self, tree: &Concrete<'_>, pieces: &mut AstPieces) {
        let mut pending = Vec::new();
        self.find_into(tree, pieces, &mut pending);
    }
}
