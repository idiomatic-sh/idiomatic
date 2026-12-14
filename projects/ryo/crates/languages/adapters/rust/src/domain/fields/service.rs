//! Implementation of `Fields`: says the grammar role of an element under its parent.

use super::interface::{ClassifyFields, FieldTree, Fields};
use super::types::{FieldClassifier, TokenBitWord, WrittenFieldTree};
use crate::domain::labels::interface::{Labels, Vocabulary as _};
use crate::domain::labels::types::{Category, Closing, Field, Following, Precedence};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{is_token, kind, kind_of, parent};
use crate::domain::syntax::types::{Kind, Leaf};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ElementReads as _, ElementReadsService, FieldCode, FileTreeWriter, Position, Tree,
    TreeRead as _, field_code_from_le_bytes,
};

/// Assign field roles using the same grammar that names their codes.
pub(crate) struct FieldsService<L> {
    /// Kind, token and vocabulary decisions made by the selected grammar.
    labels: L,
}

impl<L> FieldsService<L> {
    /// Select one grammar for the worker's field pass.
    pub(crate) const fn new(labels: L) -> Self {
        Self { labels }
    }
}

impl FieldTree for Tree<'_> {
    fn parent(&self, at: Position) -> Position {
        parent(self, at)
    }

    fn kind(&self, at: Position) -> Kind {
        kind(self, at)
    }

    fn leaf(&self, at: Position) -> Leaf {
        is_token(self, at)
    }

    fn children(&self, at: Position) -> impl Iterator<Item = Position> + '_ {
        ElementReadsService.children(self.elements, at)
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

impl<L> Fields for FieldsService<L>
where
    L: Labels,
{
    type Classifier<I: ryo_language::Instruments> = FieldClassifier<I, Self>;

    fn classifier<I>(self, instruments: I) -> Self::Classifier<I>
    where
        I: ryo_language::Instruments,
    {
        FieldClassifier {
            fields: self,
            instruments,
        }
    }

    fn field_bits(&self, field: Field) -> FieldCode {
        field_code_of(field)
    }

    fn field_of(&self, tree: &impl FieldTree, at: Position) -> Field {
        if tree.parent(at) == at {
            return Field::None;
        }
        let (parent_kind, element) = (tree.kind(tree.parent(at)), tree.kind(at));
        if tree.leaf(at) == Leaf::Token {
            return self.labels.token_role(parent_kind, element);
        }
        let role = positional_role(
            tree,
            at,
            parent_kind,
            element,
            self.labels.category(element),
        );
        if matches!(role, Field::None) {
            self.labels.kind_role(element)
        } else {
            role
        }
    }
}

/// Whether `at` comes after the first token of kind `marker` among the children of its parent.
fn after(tree: &impl FieldTree, at: Position, marker: Kind) -> Following {
    for each in tree.children(tree.parent(at)) {
        if each == at {
            return Following::Before;
        }
        if tree.leaf(each) == Leaf::Token && tree.kind(each) == marker {
            return Following::After;
        }
    }
    Following::Before
}

/// Whether the parent of `at` has no node after it.
fn closing(tree: &impl FieldTree, at: Position) -> Closing {
    let followed = tree
        .children(tree.parent(at))
        .skip_while(|each| *each != at)
        .skip(1)
        .any(|each| tree.leaf(each) == Leaf::Node);
    if followed {
        Closing::NotLast
    } else {
        Closing::Last
    }
}

/// Whether a node other than an attribute stands before `at` under its parent.
fn nodes_before(tree: &impl FieldTree, at: Position) -> Precedence {
    let before = tree
        .children(tree.parent(at))
        .take_while(|each| *each != at)
        .filter(|each| tree.leaf(*each) == Leaf::Node && tree.kind(*each) != Kind::Node(Node::Attr))
        .count();
    if before == 0 {
        Precedence::Alone
    } else {
        Precedence::Preceded
    }
}

/// Whether a node of kind `wanted` stands before `at` under its parent.
fn nodes_before_of_kind(tree: &impl FieldTree, at: Position, wanted: Kind) -> Precedence {
    let before = tree
        .children(tree.parent(at))
        .take_while(|each| *each != at)
        .filter(|each| tree.kind(*each) == wanted)
        .count();
    if before == 0 {
        Precedence::Alone
    } else {
        Precedence::Preceded
    }
}

/// The role of a node distinguished by position or category under its parent.
fn positional_role(
    tree: &impl FieldTree,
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
            Category::Expression if closing(tree, at) == Closing::Last => Field::TailExpr,
            Category::Statement | Category::Item | Category::Expression => Field::Statements,
            Category::Pattern | Category::Type | Category::Other => Field::None,
        };
    }
    if parent_node == Node::BinExpr && what == Category::Expression {
        return match nodes_before(tree, at) {
            Precedence::Alone => Field::Lhs,
            Precedence::Preceded => Field::Rhs,
        };
    }
    if parent_node == Node::IndexExpr && what == Category::Expression {
        return match nodes_before(tree, at) {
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
            && after(tree, at, Kind::Token(Token::Dot2)) == Following::After
        {
            Following::After
        } else {
            after(tree, at, Kind::Token(Token::Dot2eq))
        };
        return if marker == Following::After {
            Field::End
        } else {
            Field::Start
        };
    }
    branch_role(tree, at, parent_node, element, what)
}

/// The role of an element under a branch or loop construct.
fn branch_role(
    tree: &impl FieldTree,
    at: Position,
    parent_node: Node,
    element: Kind,
    what: Category,
) -> Field {
    if parent_node == Node::IfExpr {
        return match what {
            Category::Expression
                if after(tree, at, Kind::Token(Token::ElseKw)) == Following::After =>
            {
                Field::ElseBranch
            }
            Category::Expression if nodes_before(tree, at) == Precedence::Alone => Field::Condition,
            Category::Expression => Field::ThenBranch,
            Category::Pattern
            | Category::Type
            | Category::Item
            | Category::Statement
            | Category::Other => Field::None,
        };
    }
    if parent_node == Node::WhileExpr && what == Category::Expression {
        return if closing(tree, at) == Closing::Last {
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
            Category::Expression if closing(tree, at) == Closing::Last => Field::LoopBody,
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
    member_role(tree, at, parent_node, element, what)
}

/// The role of an element under a construct that lists members.
fn member_role(
    tree: &impl FieldTree,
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
    declaration_role(tree, at, parent_node, element, what)
}

/// The role of an element under an argument, parameter, generic list, or declaration.
fn declaration_role(
    tree: &impl FieldTree,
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
        return if nodes_before_of_kind(tree, at, Kind::Node(Node::TokenTree)) == Precedence::Alone {
            Field::Args
        } else {
            Field::Body
        };
    }
    if parent_node == Node::MacroRules && element == Kind::Node(Node::TokenTree) {
        return Field::Body;
    }
    if parent_node == Node::Impl && what == Category::Type {
        return if after(tree, at, Kind::Token(Token::ForKw)) == Following::After
            || !tree
                .children(tree.parent(at))
                .any(|each| tree.kind(each) == Kind::Token(Token::ForKw))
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

impl<I: ryo_language::Instruments> FieldTree for WrittenFieldTree<'_, I> {
    fn parent(&self, at: Position) -> Position {
        self.tree.parent_of(at)
    }

    fn kind(&self, at: Position) -> Kind {
        kind_of(self.tree.kind_of(at))
    }

    fn leaf(&self, at: Position) -> Leaf {
        is_token_bit(self.token_bits, at)
    }

    fn children(&self, at: Position) -> impl Iterator<Item = Position> + '_ {
        self.tree.children_of(at).iter().copied()
    }
}

impl<I, L> ClassifyFields for FieldClassifier<I, FieldsService<L>>
where
    I: ryo_language::Instruments,
    L: Labels,
{
    fn leaf_at(&self, token_bits: &[TokenBitWord], at: Position) -> Leaf {
        is_token_bit(token_bits, at)
    }

    fn vocabulary(&self) -> ryo_language::FieldNames {
        self.fields.labels.vocabulary(&self.instruments).names()
    }

    fn classify(
        &self,
        tree: &mut FileTreeWriter<'_, impl ryo_language::Instruments>,
        token_bits: &[TokenBitWord],
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FieldClassifier.classify)
            )));
        ryo_language::classify_written_fields(tree, |table, at| {
            self.fields.field_bits(self.fields.field_of(
                &WrittenFieldTree {
                    tree: table,
                    token_bits,
                },
                at,
            ))
        });
        self.instruments.leave(start, &[]);
    }
}
