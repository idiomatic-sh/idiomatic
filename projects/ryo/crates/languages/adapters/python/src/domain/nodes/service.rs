//! The `nodes` service: free functions named by verb over the domain's types, with no IO and no ports. It says a node's name and
//! its category, the ASDL type it is a constructor of.

#[cfg(test)]
use super::constants::STANDARD;
use super::types::{Category, Node};
#[cfg(test)]
use ryo_language::NameText;

/// The standard the node names come from, and its version.
#[cfg(test)]
#[must_use = "caller checks the pinned Python ASDL standard label"]
pub(crate) fn standard() -> NameText<'static> {
    NameText::from(STANDARD)
}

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
pub(crate) const fn category(node: Node) -> Category {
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
