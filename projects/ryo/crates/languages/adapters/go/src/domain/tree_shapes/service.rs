//! Implementation of `Shapes`: walks a concrete Go syntax tree and extracts `go/ast` pieces.

use super::interface::TreeShapes;
use super::types::{Descent, ShapeVisit, Silence};
use crate::domain::declarations::interface::Declarations as _;
use crate::domain::declarations::service::DeclarationsService;
use crate::domain::declarations::types::Grouping;
use crate::domain::expressions::interface::Expressions as _;
use crate::domain::expressions::service::ExpressionsService;
use crate::domain::expressions::types::Conversion;
use crate::domain::grammar::interface::Grammar as _;
use crate::domain::grammar::service::GrammarService;
use crate::domain::grammar::types::{ByteIndex, Concrete, GrammarForm, Index, NodePresence};
use crate::domain::nodes::types::Node;
use crate::domain::pieces::interface::Pieces as _;
use crate::domain::pieces::service::PiecesService;
use crate::domain::pieces::types::AstPieces;
use crate::domain::statements::interface::Statements as _;
use crate::domain::statements::service::StatementsService;
use crate::domain::tokens::constants::LINE_COMMENT;
use crate::domain::tokens::types::Token;

/// File-level Go syntax discovery.
#[derive(Debug)]
pub(crate) struct TreeShapesService<I> {
    /// Kit selected by the provider.
    instruments: I,
}

impl<I> TreeShapesService<I> {
    /// Bind the pass once for a linked Go provider.
    #[must_use = "returns the bound discovery service"]
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// Finds the token of a comment: the comment without the carriage return that ends a line comment on a file with Windows line ends.
fn comment(tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index, from: ByteIndex, to: ByteIndex) {
    let text = GrammarService.written(tree, at).0;
    let end = if text.starts_with(LINE_COMMENT) && text.ends_with('\r') {
        ByteIndex(to.0.saturating_sub(1))
    } else {
        to
    };
    PiecesService.token(pieces, Token::Comment, from, end);
}

/// Finds a node over the same bytes, a `CaseClause` being a `CommClause` in a `select`, as the other clauses of it are.
fn same(tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index, kind: Node) -> Descent {
    if kind == Node::StarExpr && pieces.consumed.contains(&at) {
        return Descent::Below;
    }
    let kind = if kind == Node::CaseClause
        && GrammarService.parent_form(tree, at) == Some(GrammarForm::Select)
    {
        Node::CommClause
    } else {
        kind
    };
    PiecesService.node(
        pieces,
        kind,
        GrammarService.raw(tree, at).start,
        GrammarService.ending(tree, at),
    );
    Descent::Below
}

impl<I: ryo_language::Instruments> TreeShapes for TreeShapesService<I> {
    fn build(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index, form: GrammarForm) {
        let declarations = DeclarationsService::new(&self.instruments);
        let expressions = ExpressionsService::new(&self.instruments);
        let statements = StatementsService::new(&self.instruments);
        match form {
            GrammarForm::Function | GrammarForm::Method => {
                declarations.function(tree, pieces, at);
            }
            GrammarForm::Closure => declarations.closure(tree, pieces, at),
            GrammarForm::Signature => declarations.signature(tree, pieces, at),
            GrammarForm::MethodElement => declarations.method_element(tree, pieces, at),
            GrammarForm::Union => expressions.union(tree, pieces, at),
            GrammarForm::GenericType => expressions.generic_type(tree, pieces, at),
            GrammarForm::Instantiation => expressions.instantiation(tree, pieces, at),
            GrammarForm::Call => expressions.call(tree, pieces, at, Conversion::Call),
            GrammarForm::Conversion => expressions.call(tree, pieces, at, Conversion::Written),
            GrammarForm::Unary => expressions.unary(tree, pieces, at),
            GrammarForm::Interface => expressions.interface(tree, pieces, at),
            GrammarForm::FieldDeclaration => expressions.field_declaration(tree, pieces, at),
            GrammarForm::Variadic => expressions.variadic_parameter(tree, pieces, at),
            GrammarForm::ImplicitArray => expressions.implicit_array(tree, pieces, at),
            GrammarForm::Elements => expressions.elements(tree, pieces, at),
            GrammarForm::Declaration | GrammarForm::Import => {
                declarations.declaration(tree, pieces, at);
            }
            GrammarForm::Switch => statements.clauses(tree, pieces, Node::SwitchStmt, at),
            GrammarForm::Select => statements.clauses(tree, pieces, Node::SelectStmt, at),
            GrammarForm::TypeSwitch => statements.type_switch(tree, pieces, at),
            GrammarForm::Loop => statements.repetition(tree, pieces, at),
            GrammarForm::Receive => statements.receive(tree, pieces, at),
            GrammarForm::Labeled => statements.labeled(tree, pieces, at),
            GrammarForm::Branch(jump) => statements.branch(tree, pieces, at, jump),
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
        let this = GrammarService.raw(tree, at);
        if this.presence == NodePresence::Missing {
            return Descent::Stop;
        }
        let (from, to) = (this.start, GrammarService.ending(tree, at));
        match this.form {
            GrammarForm::Spelled(kind) => {
                if this.end > this.start {
                    PiecesService.token(pieces, kind, this.start, this.end);
                }
                Descent::Stop
            }
            GrammarForm::Unspelled => {
                if this.end > this.start {
                    PiecesService.token(pieces, Token::Illegal, this.start, this.end);
                }
                Descent::Stop
            }
            GrammarForm::Inside => Descent::Stop,
            GrammarForm::Comment => {
                comment(tree, pieces, at, from, to);
                Descent::Stop
            }
            GrammarForm::Name | GrammarForm::TypeName => {
                PiecesService.node(pieces, Node::Ident, from, to);
                PiecesService.token(pieces, Token::Ident, from, to);
                Descent::Stop
            }
            GrammarForm::Dot => {
                PiecesService.node(pieces, Node::Ident, from, to);
                PiecesService.token(pieces, Token::Period, from, to);
                Descent::Stop
            }
            GrammarForm::Literal(kind) => {
                PiecesService.node(pieces, Node::BasicLit, from, to);
                PiecesService.token(pieces, kind, from, to);
                Descent::Stop
            }
            GrammarForm::Text => {
                // Preserve source spelling in syntax rows. Readers needing the literal value
                // decode it on demand from this span with syntax::decoded_at.
                PiecesService.node(pieces, Node::BasicLit, from, to);
                PiecesService.token(pieces, Token::String, from, to);
                Descent::Stop
            }
            GrammarForm::Source
            | GrammarForm::Transparent
            | GrammarForm::StatementList
            | GrammarForm::RangeClause => Descent::Below,
            GrammarForm::Broken | GrammarForm::Unknown => {
                if usize::from(GrammarService.child_count(tree, at)) == 0 && to > from {
                    PiecesService.token(pieces, Token::Illegal, from, to);
                    Descent::Stop
                } else {
                    Descent::Below
                }
            }
            GrammarForm::Node(Node::Field) | GrammarForm::Variadic if silence == Silence::Quiet => {
                Descent::Below
            }
            GrammarForm::Node(kind) => same(tree, pieces, at, kind),
            GrammarForm::Parameters => {
                PiecesService.node(pieces, Node::FieldList, from, to);
                match DeclarationsService::new(&self.instruments).fields(tree, pieces, at) {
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
            for child in GrammarService.children_back(tree, visit.at) {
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
