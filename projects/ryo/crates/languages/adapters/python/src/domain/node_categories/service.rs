//! Classify a node by the ASDL type it constructs.
use super::interface::NodeCategoriesServicePort;
use crate::domain::node::types::SyntaxFile;
use crate::domain::nodes::types::{Category, Node};
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use ryo_language::Position;

/// Classifies module, statement, and expression `Node` kinds.
const fn primary_category(node: Node) -> Option<Category> {
    if matches!(
        node,
        Node::Module | Node::Interactive | Node::Expression | Node::FunctionType
    ) {
        Some(Category::Module)
    } else if matches!(
        node,
        Node::FunctionDef
            | Node::AsyncFunctionDef
            | Node::ClassDef
            | Node::Return
            | Node::Delete
            | Node::Assign
            | Node::TypeAlias
            | Node::AugAssign
            | Node::AnnAssign
            | Node::For
            | Node::AsyncFor
            | Node::While
            | Node::If
            | Node::With
            | Node::AsyncWith
            | Node::Match
            | Node::Raise
            | Node::Try
            | Node::TryStar
            | Node::Assert
            | Node::Import
            | Node::ImportFrom
            | Node::Global
            | Node::Nonlocal
            | Node::Expr
            | Node::Pass
            | Node::Break
            | Node::Continue
    ) {
        Some(Category::Statement)
    } else if matches!(
        node,
        Node::BoolOp
            | Node::NamedExpr
            | Node::BinOp
            | Node::UnaryOp
            | Node::Lambda
            | Node::IfExp
            | Node::Dict
            | Node::Set
            | Node::ListComp
            | Node::SetComp
            | Node::DictComp
            | Node::GeneratorExp
            | Node::Await
            | Node::Yield
            | Node::YieldFrom
            | Node::Compare
            | Node::Call
            | Node::FormattedValue
            | Node::Interpolation
            | Node::JoinedStr
            | Node::TemplateStr
            | Node::Constant
            | Node::Attribute
            | Node::Subscript
            | Node::Starred
            | Node::Name
            | Node::List
            | Node::Tuple
            | Node::Slice
    ) {
        Some(Category::Expression)
    } else {
        None
    }
}

/// The standard's category of a node.
#[must_use = "caller classifies syntax nodes into ASDL categories"]
const fn category(node: Node) -> Category {
    if let Some(found) = primary_category(node) {
        return found;
    }
    if matches!(
        node,
        Node::MatchValue
            | Node::MatchSingleton
            | Node::MatchSequence
            | Node::MatchMapping
            | Node::MatchClass
            | Node::MatchStar
            | Node::MatchAs
            | Node::MatchOr
    ) {
        Category::Pattern
    } else if matches!(
        node,
        Node::Comprehension
            | Node::ExceptHandler
            | Node::Arguments
            | Node::Arg
            | Node::Keyword
            | Node::Alias
            | Node::Withitem
            | Node::MatchCase
            | Node::TypeVar
            | Node::ParamSpec
            | Node::TypeVarTuple
            | Node::TypeIgnore
    ) {
        Category::Part
    } else {
        Category::Operator
    }
}

impl From<Node> for Category {
    fn from(node: Node) -> Self {
        category(node)
    }
}

/// The classifier shared by all child reads of one relation.
#[derive(Debug)]
pub(super) struct NodeCategoriesService<I> {
    /// The requesting worker.
    instruments: I,
}
impl<I: ryo_language::Instruments> NodeCategoriesService<I> {
    /// Bind the worker before reading any children.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: ryo_language::Instruments> NodeCategoriesServicePort for NodeCategoriesService<I> {
    fn category(&self, node: Node) -> Category {
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(NodeCategoriesService.category)
            )),
            || category(node),
        )
    }
    fn expressions_of(
        &self,
        file: &SyntaxFile<'_>,
        id: Position,
    ) -> impl Iterator<Item = Position> {
        let table = file.table;
        ryo_language::Element::from((table,id)).children.iter().copied().filter(move |&child| {
            matches!(kind_of(ryo_language::Element::from((table,child)).kind), Kind::Node(node) if self.category(node) == Category::Expression)
        })
    }
}
