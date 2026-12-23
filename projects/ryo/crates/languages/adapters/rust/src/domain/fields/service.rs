//! Implementation of `FieldsServicePort`: says the grammar role of an element under its parent.
use super::interface::FieldsServicePort;
use super::types::{SiblingContext, WrittenFieldTree};
use crate::domain::labels::interface::LabelsServicePort;
use crate::domain::labels::types::{Category, Closing, Field, Following, Precedence};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;

use crate::domain::syntax::types::FieldBoundary;
use ryo_language::Element;
use ryo_language::FieldCode;
use ryo_language::FileColumns;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;

/// Bind the grammar and recorder once per worker.
#[derive(Clone)]
pub(super) struct FieldsService<I, L> {
    /// Worker recorder for the full pass.
    instruments: I,
    /// Kind, token and vocabulary decisions made by the selected grammar.
    labels: L,
}

impl<I: Instruments, L> FieldsService<I, L> {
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
                $( Field::$variant => ryo_language::FieldCode($number), )*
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
fn siblings<'a>(view: &WrittenFieldTree<'a>) -> impl Iterator<Item = Position> + 'a {
    Element::from((view.tree, Element::from((view.tree, view.at)).parent))
        .children
        .iter()
        .copied()
}

/// Whether the parent of the current element has no node after it.
fn closing(view: &WrittenFieldTree<'_>) -> Closing {
    let followed = siblings(view)
        .skip_while(|each| *each != view.at)
        .skip(1)
        .any(|each| {
            matches!(
                syntax_types::kind_of(Element::from((view.tree, each)).kind),
                Kind::Node(_)
            )
        });
    if followed {
        Closing::NotLast
    } else {
        Closing::Last
    }
}

/// Whether a node other than an attribute stands before `view.at` under its parent.
fn nodes_before(view: &WrittenFieldTree<'_>) -> Precedence {
    let before = siblings(view)
        .take_while(|each| *each != view.at)
        .filter(|each|matches!(syntax_types::kind_of(Element::from((view.tree,*each)).kind),Kind::Node(node) if node!=Node::Attr))
        .count();
    if before == 0 {
        Precedence::Alone
    } else {
        Precedence::Preceded
    }
}

/// Whether a node of kind `wanted` stands before `view.at` under its parent.
fn nodes_before_of_kind(view: &WrittenFieldTree<'_>, wanted: Kind) -> Precedence {
    let before = siblings(view)
        .take_while(|each| *each != view.at)
        .filter(|each| syntax_types::kind_of(Element::from((view.tree, *each)).kind) == wanted)
        .count();
    if before == 0 {
        Precedence::Alone
    } else {
        Precedence::Preceded
    }
}

/// The role of a node distinguished by position or category under its parent.
fn positional_role(
    view: SiblingContext,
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
            Category::Expression if view.closing == Closing::Last => Field::TailExpr,
            Category::Statement | Category::Item | Category::Expression => Field::Statements,
            Category::Pattern | Category::Type | Category::Other => Field::None,
        };
    }
    if parent_node == Node::BinExpr && what == Category::Expression {
        return match view.prior {
            Precedence::Alone => Field::Lhs,
            Precedence::Preceded => Field::Rhs,
        };
    }
    if parent_node == Node::IndexExpr && what == Category::Expression {
        return match view.prior {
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
        return if view.separator == Following::After {
            Field::End
        } else {
            Field::Start
        };
    }
    branch_role(view, parent_node, element, what)
}

/// The role of an element under a branch or loop construct.
fn branch_role(view: SiblingContext, parent_node: Node, element: Kind, what: Category) -> Field {
    if parent_node == Node::IfExpr {
        return match what {
            Category::Expression if view.separator == Following::After => Field::ElseBranch,
            Category::Expression if view.prior == Precedence::Alone => Field::Condition,
            Category::Expression => Field::ThenBranch,
            Category::Pattern
            | Category::Type
            | Category::Item
            | Category::Statement
            | Category::Other => Field::None,
        };
    }
    if parent_node == Node::WhileExpr && what == Category::Expression {
        return if view.closing == Closing::Last {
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
            Category::Expression if view.closing == Closing::Last => Field::LoopBody,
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
    member_role(view, parent_node, element, what)
}

/// The role of an element under a construct that lists members.
fn member_role(view: SiblingContext, parent_node: Node, element: Kind, what: Category) -> Field {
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
    declaration_role(view, parent_node, element, what)
}

/// The role of an element under an argument, parameter, generic list, or declaration.
fn declaration_role(
    view: SiblingContext,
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
        return if view.trees == Precedence::Alone {
            Field::Args
        } else {
            Field::Body
        };
    }
    if parent_node == Node::MacroRules && element == Kind::Node(Node::TokenTree) {
        return Field::Body;
    }
    if parent_node == Node::Impl && what == Category::Type {
        return if view.separator == Following::Before {
            Field::Trait
        } else {
            Field::SelfTy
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

impl<I, L> FieldsServicePort for FieldsService<I, L>
where
    I: Instruments,
    L: LabelsServicePort<Instruments = I>,
{
    type Instruments = I;

    fn role(&self, parent: Kind, element: Kind, siblings: SiblingContext) -> FieldCode {
        let role = positional_role(siblings, parent, element, self.labels.category(element));
        self.field_bits(if role == Field::None {
            self.labels.kind_role(element)
        } else {
            role
        })
    }

    fn token_role(&self, parent: Kind, token: Kind) -> Field {
        self.labels.token_role(parent, token)
    }

    fn field_bits(&self, field: Field) -> FieldCode {
        field_code_of(field)
    }

    fn vocabulary(&self) -> FieldNames {
        self.labels.names()
    }

    fn classify<'a>(
        &'a self,
        boundaries: &'a [FieldBoundary],
    ) -> impl Fn(&FileColumns, Position) -> FieldCode + 'a {
        let pass = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(FieldClassifier.classify)
        )));
        move |table, at| {
            // The tree owner drops this callback after the last field is written.
            let _scope = &pass;
            let parent = Element::from((table, at)).parent;
            if parent == at {
                return self.field_bits(Field::None);
            }
            let (parent_kind, element) = (
                syntax_types::kind_of(Element::from((table, parent)).kind),
                syntax_types::kind_of(Element::from((table, at)).kind),
            );
            if matches!(element, Kind::Token(_)) {
                return self.field_bits(self.token_role(parent_kind, element));
            }
            let separator = if matches!(
                parent_kind,
                Kind::Node(Node::IfExpr | Node::Impl | Node::RangePat | Node::RangeExpr)
            ) {
                let index = boundaries.partition_point(|boundary| boundary.parent < parent);
                boundaries
                    .get(index)
                    .filter(|boundary| boundary.parent == parent)
                    .map_or(Following::Unseparated, |boundary| {
                        if at < boundary.next {
                            Following::Before
                        } else {
                            Following::After
                        }
                    })
            } else {
                Following::Unseparated
            };
            let view = WrittenFieldTree {
                tree: table,
                at,
                separator,
            };
            let prior = if matches!(
                parent_kind,
                Kind::Node(Node::BinExpr | Node::IndexExpr | Node::IfExpr)
            ) {
                nodes_before(&view)
            } else {
                Precedence::Alone
            };
            let trees = if parent_kind == Kind::Node(Node::MacroDef) {
                nodes_before_of_kind(&view, Kind::Node(Node::TokenTree))
            } else {
                Precedence::Alone
            };
            let closing = if matches!(
                parent_kind,
                Kind::Node(Node::WhileExpr | Node::ForExpr | Node::StmtList)
            ) {
                closing(&view)
            } else {
                Closing::Last
            };
            self.role(
                parent_kind,
                element,
                SiblingContext {
                    prior,
                    trees,
                    closing,
                    separator: view.separator,
                },
            )
        }
    }
}
