//! Implementation of `Labels`: grammar categories and kind-determined field roles.

use super::interface::Labels;
use super::types::{Category, Field};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;

/// Table mapping syntax node kinds with fixed field roles to their `Field`.
const KIND_ROLES: &[(Node, Field)] = &[
    (Node::Name, Field::Name),
    (Node::NameRef, Field::NameRef),
    (Node::Path, Field::Path),
    (Node::PathSegment, Field::Segment),
    (Node::Visibility, Field::Visibility),
    (Node::Attr, Field::Attrs),
    (Node::Lifetime, Field::Lifetime),
    (Node::Label, Field::Label),
    (Node::Abi, Field::Abi),
    (Node::Rename, Field::Rename),
    (Node::GenericParamList, Field::GenericParamList),
    (Node::GenericArgList, Field::GenericArgList),
    (Node::WhereClause, Field::WhereClause),
    (Node::ParamList, Field::ParamList),
    (Node::RetType, Field::RetType),
    (Node::ArgList, Field::ArgList),
    (Node::ItemList, Field::ItemList),
    (Node::AssocItemList, Field::AssocItemList),
    (Node::RecordFieldList, Field::RecordFieldList),
    (Node::TupleFieldList, Field::TupleFieldList),
    (Node::VariantList, Field::VariantList),
    (Node::MatchArmList, Field::MatchArmList),
    (Node::StmtList, Field::StmtList),
    (Node::UseTreeList, Field::UseTreeList),
    (Node::RecordExprFieldList, Field::RecordExprFieldList),
    (Node::RecordPatFieldList, Field::RecordPatFieldList),
    (Node::UseTree, Field::UseTree),
    (Node::LetElse, Field::LetElse),
];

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
    type Vocabulary<'i, I: ryo_language::Instruments + 'i> = super::types::OrderedLabels<'i, I>;
    fn vocabulary<'i, I>(&self, instruments: &'i I) -> Self::Vocabulary<'i, I>
    where
        I: ryo_language::Instruments,
    {
        super::types::OrderedLabels { instruments }
    }

    fn field_name(&self, field: Field) -> ryo_language::NameText<'static> {
        ryo_language::NameText::from(<&'static str>::from(field))
    }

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
        KIND_ROLES
            .iter()
            .find_map(|(kind, field)| (*kind == node).then_some(*field))
            .unwrap_or(Field::None)
    }
}

impl<I: ryo_language::Instruments> super::interface::Vocabulary
    for super::types::OrderedLabels<'_, I>
{
    fn names(&self) -> ryo_language::FieldNames {
        use strum::IntoEnumIterator as _;
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(OrderedLabels.names)
            )));
        let names = ryo_language::FieldNames(
            Field::iter()
                .map(|field| LabelsService.field_name(field))
                .collect(),
        );
        self.instruments.leave(mark, &[]);
        names
    }
}
