//! Implementation of `FieldsServicePort`: says the grammar role of an element under its parent.

use super::interface::FieldsServicePort;
use super::types::{TokenBitWord, WrittenFieldTree};
use crate::domain::labels::interface::LabelsServicePort;
use crate::domain::labels::types::{Category, Closing, Field, Following, Precedence};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::{Kind, Leaf};
use crate::domain::tokens::types::Token;
use ryo_language::{FieldCode, Position, TreeRead as _, field_code_from_le_bytes};

/// Bind the grammar and recorder once per worker.
pub(super) struct FieldsService<I, L> {
    /// Worker recorder for the full pass.
    instruments: I,
    /// Kind, token and vocabulary decisions made by the selected grammar.
    labels: L,
}

impl<I: ryo_language::Instruments, L> FieldsService<I, L> {
    /// Retain the caller's labels across files.
    pub(super) const fn new(instruments: I, labels: L) -> Self {
        Self {
            instruments,
            labels,
        }
    }
}

/// Maps every `Field` variant to its exact `u16` ordinal without `as_conversions`.
macro_rules! field_codes {
    ($( $variant:ident = $number:expr, )*) => {
        const fn field_code_of(field: Field) -> FieldCode {
            match field {
                $( Field::$variant => field_code_from_le_bytes(u16::to_le_bytes($number)), )*
            }
        }
    };
}

field_codes! {
    None = 0_u16,
    Name = 1_u16,
    NameRef = 2_u16,
    Path = 3_u16,
    Segment = 4_u16,
    Qualifier = 5_u16,
    Visibility = 6_u16,
    Attrs = 7_u16,
    Lifetime = 8_u16,
    Label = 9_u16,
    Abi = 10_u16,
    Rename = 11_u16,
    GenericParamList = 12_u16,
    GenericArgList = 13_u16,
    WhereClause = 14_u16,
    ParamList = 15_u16,
    RetType = 16_u16,
    ArgList = 17_u16,
    ItemList = 18_u16,
    AssocItemList = 19_u16,
    RecordFieldList = 20_u16,
    TupleFieldList = 21_u16,
    VariantList = 22_u16,
    MatchArmList = 23_u16,
    StmtList = 24_u16,
    UseTreeList = 25_u16,
    RecordExprFieldList = 26_u16,
    RecordPatFieldList = 27_u16,
    UseTree = 28_u16,
    LetElse = 29_u16,
    Items = 30_u16,
    Statements = 31_u16,
    TailExpr = 32_u16,
    Expr = 33_u16,
    Pat = 34_u16,
    Ty = 35_u16,
    Fields = 36_u16,
    Variants = 37_u16,
    Params = 38_u16,
    Args = 39_u16,
    Arms = 40_u16,
    Bounds = 41_u16,
    Predicates = 42_u16,
    Condition = 43_u16,
    ThenBranch = 44_u16,
    ElseBranch = 45_u16,
    LoopBody = 46_u16,
    Iterable = 47_u16,
    Receiver = 48_u16,
    Lhs = 49_u16,
    Rhs = 50_u16,
    Op = 51_u16,
    Base = 52_u16,
    Index = 53_u16,
    Start = 54_u16,
    End = 55_u16,
    Spread = 56_u16,
    Initializer = 57_u16,
    Guard = 58_u16,
    Body = 59_u16,
    SelfTy = 60_u16,
    Trait = 61_u16,
    DefaultType = 62_u16,
    DefaultVal = 63_u16,
    Keyword = 64_u16,
}

/// Direct children of the recorded parent, in source order.
fn siblings<'a>(
    view: &WrittenFieldTree<'a, impl ryo_language::Instruments>,
) -> impl Iterator<Item = Position> + 'a {
    view.tree.children_of(view.parent).iter().copied()
}

/// Whether `at` comes after the first token of kind `marker` among the children of its parent.
fn after(
    view: &WrittenFieldTree<'_, impl ryo_language::Instruments>,
    at: Position,
    marker: Kind,
) -> Following {
    for each in siblings(view) {
        if each == at {
            return Following::Before;
        }
        if is_token_bit(view.token_bits, each) == Leaf::Token
            && kind_of(view.tree.kind_of(each)) == marker
        {
            return Following::After;
        }
    }
    Following::Before
}

/// Whether the parent of `at` has no node after it.
fn closing(view: &WrittenFieldTree<'_, impl ryo_language::Instruments>, at: Position) -> Closing {
    let followed = siblings(view)
        .skip_while(|each| *each != at)
        .skip(1)
        .any(|each| is_token_bit(view.token_bits, each) == Leaf::Node);
    if followed {
        Closing::NotLast
    } else {
        Closing::Last
    }
}

/// Whether a node other than an attribute stands before `at` under its parent.
fn nodes_before(
    view: &WrittenFieldTree<'_, impl ryo_language::Instruments>,
    at: Position,
) -> Precedence {
    let before = siblings(view)
        .take_while(|each| *each != at)
        .filter(|each| {
            is_token_bit(view.token_bits, *each) == Leaf::Node
                && kind_of(view.tree.kind_of(*each)) != Kind::Node(Node::Attr)
        })
        .count();
    if before == 0 {
        Precedence::Alone
    } else {
        Precedence::Preceded
    }
}

/// Whether a node of kind `wanted` stands before `at` under its parent.
fn nodes_before_of_kind(
    view: &WrittenFieldTree<'_, impl ryo_language::Instruments>,
    at: Position,
    wanted: Kind,
) -> Precedence {
    let before = siblings(view)
        .take_while(|each| *each != at)
        .filter(|each| kind_of(view.tree.kind_of(*each)) == wanted)
        .count();
    if before == 0 {
        Precedence::Alone
    } else {
        Precedence::Preceded
    }
}

/// The role of a node distinguished by position or category under its parent.
fn positional_role(
    view: &WrittenFieldTree<'_, impl ryo_language::Instruments>,
    at: Position,
    parent_kind: Kind,
    element: Kind,
    what: Category,
) -> Field {
    let Kind::Node(parent_node) = parent_kind else {
        return Field::None;
    };
    if matches!(
        parent_node,
        Node::SourceFile | Node::ItemList | Node::AssocItemList | Node::ExternItemList
    ) {
        return match what {
            Category::Item => Field::Items,
            Category::Expression
            | Category::Pattern
            | Category::Type
            | Category::Statement
            | Category::Other => Field::None,
        };
    }
    if parent_node == Node::StmtList {
        return match what {
            Category::Expression if closing(view, at) == Closing::Last => Field::TailExpr,
            Category::Statement | Category::Item | Category::Expression => Field::Statements,
            Category::Pattern | Category::Type | Category::Other => Field::None,
        };
    }
    if parent_node == Node::BinExpr && what == Category::Expression {
        return match nodes_before(view, at) {
            Precedence::Alone => Field::Lhs,
            Precedence::Preceded => Field::Rhs,
        };
    }
    if parent_node == Node::IndexExpr && what == Category::Expression {
        return match nodes_before(view, at) {
            Precedence::Alone => Field::Base,
            Precedence::Preceded => Field::Index,
        };
    }
    if parent_node == Node::MethodCallExpr && what == Category::Expression {
        return Field::Receiver;
    }
    if parent_node == Node::LetStmt {
        return match what {
            Category::Pattern => Field::Pat,
            Category::Type => Field::Ty,
            Category::Expression => Field::Initializer,
            Category::Item | Category::Statement | Category::Other => Field::None,
        };
    }
    if matches!(parent_node, Node::RangeExpr | Node::RangePat) && what != Category::Other {
        let marker = if parent_node == Node::RangeExpr
            && after(view, at, Kind::Token(Token::Dot2)) == Following::After
        {
            Following::After
        } else {
            after(view, at, Kind::Token(Token::Dot2eq))
        };
        return if marker == Following::After {
            Field::End
        } else {
            Field::Start
        };
    }
    branch_role(view, at, parent_node, element, what)
}

/// The role of an element under a branch or loop construct.
fn branch_role(
    view: &WrittenFieldTree<'_, impl ryo_language::Instruments>,
    at: Position,
    parent_node: Node,
    element: Kind,
    what: Category,
) -> Field {
    if parent_node == Node::IfExpr {
        return match what {
            Category::Expression
                if after(view, at, Kind::Token(Token::ElseKw)) == Following::After =>
            {
                Field::ElseBranch
            }
            Category::Expression if nodes_before(view, at) == Precedence::Alone => Field::Condition,
            Category::Expression => Field::ThenBranch,
            Category::Pattern
            | Category::Type
            | Category::Item
            | Category::Statement
            | Category::Other => Field::None,
        };
    }
    if parent_node == Node::WhileExpr && what == Category::Expression {
        return if closing(view, at) == Closing::Last {
            Field::LoopBody
        } else {
            Field::Condition
        };
    }
    if parent_node == Node::LoopExpr && element == Kind::Node(Node::BlockExpr) {
        return Field::LoopBody;
    }
    if parent_node == Node::ForExpr {
        return match what {
            Category::Pattern => Field::Pat,
            Category::Expression if closing(view, at) == Closing::Last => Field::LoopBody,
            Category::Expression => Field::Iterable,
            Category::Type | Category::Item | Category::Statement | Category::Other => Field::None,
        };
    }
    if parent_node == Node::MatchExpr && what == Category::Expression {
        return Field::Expr;
    }
    if parent_node == Node::MatchArm {
        return match what {
            Category::Pattern => Field::Pat,
            Category::Expression => Field::Expr,
            Category::Type | Category::Item | Category::Statement | Category::Other => {
                if element == Kind::Node(Node::MatchGuard) {
                    Field::Guard
                } else {
                    Field::None
                }
            }
        };
    }
    if parent_node == Node::MatchArmList && element == Kind::Node(Node::MatchArm) {
        return Field::Arms;
    }
    if parent_node == Node::MatchGuard && what == Category::Expression {
        return Field::Condition;
    }
    member_role(view, at, parent_node, element, what)
}

/// The role of an element under a construct that lists members.
fn member_role(
    view: &WrittenFieldTree<'_, impl ryo_language::Instruments>,
    at: Position,
    parent_node: Node,
    element: Kind,
    what: Category,
) -> Field {
    if parent_node == Node::RecordExprFieldList {
        if element == Kind::Node(Node::RecordExprField) {
            return Field::Fields;
        }
        return if what == Category::Expression {
            Field::Spread
        } else {
            Field::None
        };
    }
    if parent_node == Node::RecordFieldList && element == Kind::Node(Node::RecordField) {
        return Field::Fields;
    }
    if parent_node == Node::TupleFieldList && element == Kind::Node(Node::TupleField) {
        return Field::Fields;
    }
    if parent_node == Node::RecordPatFieldList && element == Kind::Node(Node::RecordPatField) {
        return Field::Fields;
    }
    if parent_node == Node::VariantList && element == Kind::Node(Node::Variant) {
        return Field::Variants;
    }
    if matches!(
        parent_node,
        Node::TupleExpr | Node::ArrayExpr | Node::TuplePat | Node::TupleType | Node::TupleStructPat
    ) && what != Category::Other
    {
        return Field::Fields;
    }
    declaration_role(view, at, parent_node, element, what)
}

/// The role of an element under an argument, parameter, generic list, or declaration.
fn declaration_role(
    view: &WrittenFieldTree<'_, impl ryo_language::Instruments>,
    at: Position,
    parent_node: Node,
    element: Kind,
    what: Category,
) -> Field {
    if parent_node == Node::ArgList && what == Category::Expression {
        return Field::Args;
    }
    if parent_node == Node::ParamList
        && matches!(element, Kind::Node(Node::Param | Node::SelfParam))
    {
        return Field::Params;
    }
    if parent_node == Node::GenericParamList
        && matches!(
            element,
            Kind::Node(Node::TypeParam | Node::ConstParam | Node::LifetimeParam)
        )
    {
        return Field::Params;
    }
    if parent_node == Node::GenericArgList
        && matches!(
            element,
            Kind::Node(Node::TypeArg | Node::ConstArg | Node::LifetimeArg | Node::AssocTypeArg)
        )
    {
        return Field::Args;
    }
    if parent_node == Node::WhereClause && element == Kind::Node(Node::WherePred) {
        return Field::Predicates;
    }
    if parent_node == Node::TypeBoundList && element == Kind::Node(Node::TypeBound) {
        return Field::Bounds;
    }
    if parent_node == Node::Fn && element == Kind::Node(Node::BlockExpr) {
        return Field::Body;
    }
    if matches!(parent_node, Node::Const | Node::Static) {
        return match what {
            Category::Type => Field::Ty,
            Category::Expression => Field::Body,
            Category::Pattern | Category::Item | Category::Statement | Category::Other => {
                Field::None
            }
        };
    }
    if parent_node == Node::ClosureExpr && what == Category::Expression {
        return Field::Body;
    }
    if parent_node == Node::MacroDef && element == Kind::Node(Node::TokenTree) {
        return if nodes_before_of_kind(view, at, Kind::Node(Node::TokenTree)) == Precedence::Alone {
            Field::Args
        } else {
            Field::Body
        };
    }
    if parent_node == Node::MacroRules && element == Kind::Node(Node::TokenTree) {
        return Field::Body;
    }
    if parent_node == Node::Impl && what == Category::Type {
        return if after(view, at, Kind::Token(Token::ForKw)) == Following::After
            || !siblings(view)
                .any(|each| kind_of(view.tree.kind_of(each)) == Kind::Token(Token::ForKw))
        {
            Field::SelfTy
        } else {
            Field::Trait
        };
    }
    if parent_node == Node::TypeParam && what == Category::Type {
        return Field::DefaultType;
    }
    if parent_node == Node::ConstParam {
        if element == Kind::Node(Node::ConstArg) {
            return Field::DefaultVal;
        }
        return if what == Category::Type {
            Field::Ty
        } else {
            Field::None
        };
    }
    binding_role(parent_node, element, what)
}

/// The role of an element under a parameter, field, pattern, unary expression, or path.
fn binding_role(parent_node: Node, element: Kind, what: Category) -> Field {
    if matches!(
        parent_node,
        Node::Param
            | Node::SelfParam
            | Node::RecordField
            | Node::TupleField
            | Node::TypeAlias
            | Node::CastExpr
            | Node::RefType
            | Node::PtrType
            | Node::SliceType
            | Node::ArrayType
            | Node::ParenType
    ) && what == Category::Type
    {
        return Field::Ty;
    }
    if matches!(
        parent_node,
        Node::Param | Node::RecordPatField | Node::RefPat | Node::BoxPat | Node::ParenPat
    ) && what == Category::Pattern
    {
        return Field::Pat;
    }
    if matches!(
        parent_node,
        Node::Variant
            | Node::RecordExprField
            | Node::FieldExpr
            | Node::CallExpr
            | Node::PrefixExpr
            | Node::RefExpr
            | Node::TryExpr
            | Node::AwaitExpr
            | Node::CastExpr
            | Node::ParenExpr
            | Node::ReturnExpr
            | Node::BreakExpr
            | Node::ExprStmt
    ) && what == Category::Expression
    {
        return Field::Expr;
    }
    if matches!(
        parent_node,
        Node::PathExpr
            | Node::PathType
            | Node::PathPat
            | Node::TupleStructPat
            | Node::RecordPat
            | Node::RecordExpr
            | Node::MacroCall
            | Node::PathMeta
            | Node::UseTree
    ) && element == Kind::Node(Node::Path)
    {
        return Field::Path;
    }
    if parent_node == Node::Path && element == Kind::Node(Node::Path) {
        return Field::Qualifier;
    }
    Field::None
}

/// Tests whether the element at `at` was recorded as a token leaf in `token_bits`.
fn is_token_bit(token_bits: &[TokenBitWord], at: Position) -> Leaf {
    let idx = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
    let set = token_bits
        .get(idx / 64_usize)
        .is_some_and(|word| (word.0 & (1_u64 << (idx % 64_usize))) != 0_u64);
    if set { Leaf::Token } else { Leaf::Node }
}

impl<I, L> FieldsServicePort for FieldsService<I, L>
where
    I: ryo_language::Instruments,
    L: LabelsServicePort<Instruments = I>,
{
    type Instruments = I;

    fn field_bits(&self, field: Field) -> FieldCode {
        field_code_of(field)
    }

    fn leaf_at(&self, token_bits: &[TokenBitWord], at: Position) -> Leaf {
        is_token_bit(token_bits, at)
    }

    fn vocabulary(&self) -> ryo_language::FieldNames {
        self.labels.names()
    }

    fn classify<'a>(
        &'a self,
        token_bits: &'a [TokenBitWord],
    ) -> impl Fn(&ryo_language::FileTree<I>, Position) -> FieldCode + 'a {
        let pass = self.instruments.span(ryo_language::PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(FieldClassifier.classify)
        )));
        move |table, at| {
            // The tree owner drops this callback after the last field is written.
            let _scope = &pass;
            let parent = table.parent_of(at);
            if parent == at {
                return self.field_bits(Field::None);
            }
            let (parent_kind, element) =
                (kind_of(table.kind_of(parent)), kind_of(table.kind_of(at)));
            if self.leaf_at(token_bits, at) == Leaf::Token {
                return self.field_bits(self.labels.token_role(parent_kind, element));
            }
            let role = positional_role(
                &WrittenFieldTree {
                    tree: table,
                    token_bits,
                    parent,
                },
                at,
                parent_kind,
                element,
                self.labels.category(element),
            );
            self.field_bits(if matches!(role, Field::None) {
                self.labels.kind_role(element)
            } else {
                role
            })
        }
    }
}
