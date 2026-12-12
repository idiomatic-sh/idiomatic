//! Implementation of `Labels`: grammar categories and kind-determined field roles.

use super::interface::Labels;
use super::types::{Category, Field};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;

/// Maps naming, path, and metadata nodes to their fixed `Field` role.
const fn fixed_role_naming(node: Node) -> Option<Field> {
    if matches!(node, Node::Name) {
        Some(Field::Name)
    } else if matches!(node, Node::NameRef) {
        Some(Field::NameRef)
    } else if matches!(node, Node::Path) {
        Some(Field::Path)
    } else if matches!(node, Node::PathSegment) {
        Some(Field::Segment)
    } else if matches!(node, Node::Visibility) {
        Some(Field::Visibility)
    } else if matches!(node, Node::Attr) {
        Some(Field::Attrs)
    } else if matches!(node, Node::Lifetime) {
        Some(Field::Lifetime)
    } else {
        None
    }
}

/// Maps header, generic, and signature nodes to their fixed `Field` role.
const fn fixed_role_header(node: Node) -> Option<Field> {
    if matches!(node, Node::Label) {
        Some(Field::Label)
    } else if matches!(node, Node::Abi) {
        Some(Field::Abi)
    } else if matches!(node, Node::Rename) {
        Some(Field::Rename)
    } else if matches!(node, Node::GenericParamList) {
        Some(Field::GenericParamList)
    } else if matches!(node, Node::GenericArgList) {
        Some(Field::GenericArgList)
    } else if matches!(node, Node::WhereClause) {
        Some(Field::WhereClause)
    } else if matches!(node, Node::ParamList) {
        Some(Field::ParamList)
    } else {
        None
    }
}

/// Maps call, return, item, and field-list nodes to their fixed `Field` role.
const fn fixed_role_items(node: Node) -> Option<Field> {
    if matches!(node, Node::RetType) {
        Some(Field::RetType)
    } else if matches!(node, Node::ArgList) {
        Some(Field::ArgList)
    } else if matches!(node, Node::ItemList) {
        Some(Field::ItemList)
    } else if matches!(node, Node::AssocItemList) {
        Some(Field::AssocItemList)
    } else if matches!(node, Node::RecordFieldList) {
        Some(Field::RecordFieldList)
    } else if matches!(node, Node::TupleFieldList) {
        Some(Field::TupleFieldList)
    } else if matches!(node, Node::VariantList) {
        Some(Field::VariantList)
    } else {
        None
    }
}

/// Maps match, statement, record-pattern, and use-tree nodes to their fixed `Field` role.
const fn fixed_role_records(node: Node) -> Option<Field> {
    if matches!(node, Node::MatchArmList) {
        Some(Field::MatchArmList)
    } else if matches!(node, Node::StmtList) {
        Some(Field::StmtList)
    } else if matches!(node, Node::UseTreeList) {
        Some(Field::UseTreeList)
    } else if matches!(node, Node::RecordExprFieldList) {
        Some(Field::RecordExprFieldList)
    } else if matches!(node, Node::RecordPatFieldList) {
        Some(Field::RecordPatFieldList)
    } else if matches!(node, Node::UseTree) {
        Some(Field::UseTree)
    } else if matches!(node, Node::LetElse) {
        Some(Field::LetElse)
    } else {
        None
    }
}

/// Classifies `node` if it is an expression syntax kind.
const fn as_expression(node: Node) -> Option<Category> {
    if matches!(
        node,
        Node::ArrayExpr
            | Node::AsmExpr
            | Node::AwaitExpr
            | Node::BecomeExpr
            | Node::BinExpr
            | Node::BlockExpr
            | Node::BreakExpr
            | Node::CallExpr
            | Node::CastExpr
            | Node::ClosureExpr
            | Node::ContinueExpr
            | Node::FieldExpr
            | Node::FormatArgsExpr
            | Node::ForExpr
            | Node::IfExpr
            | Node::IncludeBytesExpr
            | Node::IndexExpr
            | Node::LetExpr
            | Node::Literal
            | Node::LoopExpr
            | Node::MacroExpr
            | Node::MatchExpr
            | Node::MethodCallExpr
            | Node::OffsetOfExpr
            | Node::ParenExpr
            | Node::PathExpr
            | Node::PrefixExpr
            | Node::RangeExpr
            | Node::RecordExpr
            | Node::RefExpr
            | Node::ReturnExpr
            | Node::TryExpr
            | Node::TupleExpr
            | Node::UnderscoreExpr
            | Node::WhileExpr
            | Node::YeetExpr
            | Node::YieldExpr
    ) {
        Some(Category::Expression)
    } else {
        None
    }
}

/// Classifies `node` if it is a pattern syntax kind.
const fn as_pattern(node: Node) -> Option<Category> {
    if matches!(
        node,
        Node::BoxPat
            | Node::ConstBlockPat
            | Node::DerefPat
            | Node::IdentPat
            | Node::LiteralPat
            | Node::MacroPat
            | Node::OrPat
            | Node::ParenPat
            | Node::PathPat
            | Node::RangePat
            | Node::RecordPat
            | Node::RefPat
            | Node::RestPat
            | Node::SlicePat
            | Node::TuplePat
            | Node::TupleStructPat
            | Node::WildcardPat
    ) {
        Some(Category::Pattern)
    } else {
        None
    }
}

/// Classifies `node` if it is a type syntax kind.
const fn as_type(node: Node) -> Option<Category> {
    if matches!(
        node,
        Node::ArrayType
            | Node::DynTraitType
            | Node::FnPtrType
            | Node::ForType
            | Node::ImplTraitType
            | Node::InferType
            | Node::MacroType
            | Node::NeverType
            | Node::ParenType
            | Node::PathType
            | Node::PtrType
            | Node::RefType
            | Node::SliceType
            | Node::TupleType
    ) {
        Some(Category::Type)
    } else {
        None
    }
}

/// Classifies `node` if it is an item syntax kind.
const fn as_item(node: Node) -> Option<Category> {
    if matches!(
        node,
        Node::Const
            | Node::Enum
            | Node::ExternBlock
            | Node::ExternCrate
            | Node::Fn
            | Node::Impl
            | Node::MacroCall
            | Node::MacroDef
            | Node::MacroRules
            | Node::Module
            | Node::Static
            | Node::Struct
            | Node::Trait
            | Node::TypeAlias
            | Node::Union
            | Node::Use
    ) {
        Some(Category::Item)
    } else {
        None
    }
}

/// Stateless service implementing `Labels`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LabelsService;

impl Labels for LabelsService {
    fn category(&self, element: Kind) -> Category {
        let Kind::Node(node) = element else {
            return Category::Other;
        };
        if let Some(found) = as_expression(node)
            .or_else(|| as_pattern(node))
            .or_else(|| as_type(node))
            .or_else(|| as_item(node))
        {
            found
        } else if matches!(node, Node::ExprStmt | Node::LetStmt) {
            Category::Statement
        } else {
            Category::Other
        }
    }

    fn token_role(&self, parent_kind: Kind, element: Kind) -> Field {
        if matches!(
            (parent_kind, element),
            (
                Kind::Node(Node::BinExpr),
                Kind::Token(
                    Token::Plus
                        | Token::Minus
                        | Token::Star
                        | Token::Slash
                        | Token::Percent
                        | Token::Shl
                        | Token::Shr
                        | Token::Caret
                        | Token::Pipe
                        | Token::Amp
                        | Token::Pipe2
                        | Token::Amp2
                        | Token::Eq2
                        | Token::Neq
                        | Token::Lteq
                        | Token::Gteq
                        | Token::LAngle
                        | Token::RAngle
                        | Token::Eq
                        | Token::Pluseq
                        | Token::Minuseq
                        | Token::Stareq
                        | Token::Slasheq
                        | Token::Percenteq
                        | Token::Shleq
                        | Token::Shreq
                        | Token::Careteq
                        | Token::Pipeeq
                        | Token::Ampeq
                )
            ) | (
                Kind::Node(Node::PrefixExpr),
                Kind::Token(Token::Minus | Token::Bang | Token::Star)
            ) | (
                Kind::Node(Node::RangeExpr | Node::RangePat),
                Kind::Token(Token::Dot2 | Token::Dot2eq)
            )
        ) {
            Field::Op
        } else if parent_kind == Kind::Node(Node::CfgAtom) && element == Kind::Token(Token::Ident) {
            Field::Keyword
        } else {
            Field::None
        }
    }

    fn kind_role(&self, element: Kind) -> Field {
        let Kind::Node(node) = element else {
            return Field::None;
        };
        fixed_role_naming(node)
            .or_else(|| fixed_role_header(node))
            .or_else(|| fixed_role_items(node))
            .or_else(|| fixed_role_records(node))
            .unwrap_or(Field::None)
    }
}
