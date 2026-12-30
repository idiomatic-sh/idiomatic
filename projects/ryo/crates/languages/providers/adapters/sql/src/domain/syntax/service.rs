//! SQL grammar vocabulary and exact static production closures.

use super::constants::SQL_FIXED_OPERATORS;
use super::interface::SyntaxServicePort;
use super::types::{self, Kind};
use crate::domain::extras::types::Extra;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::schema::{
    BuiltGrammarClosure, ClosureRowSpec, LeafClosureSpec,
};
use ryo_language::connection::concepts::vocabulary::types::{KindRange, WalkVocabulary};
use ryo_language::{Flag, GrammarClosure, Instruments, KindBits, NameText, PointName};
use strum::IntoEnumIterator as _;

ryo_language::kinds!(@names pub(super), types);

/// All concrete SQL expression production kinds.
const EXPR_NODES: &[Node] = &[
    Node::BinaryExpr,
    Node::UnaryExpr,
    Node::IsNullExpr,
    Node::BetweenExpr,
    Node::InListExpr,
    Node::InSubqueryExpr,
    Node::ExistsExpr,
    Node::CaseExpr,
    Node::CastExpr,
    Node::FunctionCall,
    Node::SubqueryExpr,
    Node::NestedExpr,
    Node::ColumnRef,
    Node::NumberLit,
    Node::StringLit,
    Node::BooleanLit,
    Node::NullLit,
    Node::OtherExpr,
    Node::Wildcard,
];

/// Top-level SQL statement production kinds.
const STMT_NODES: &[Node] = &[
    Node::Query,
    Node::InsertStmt,
    Node::UpdateStmt,
    Node::DeleteStmt,
    Node::CreateTableStmt,
    Node::CreateViewStmt,
    Node::AlterTableStmt,
    Node::OtherStmt,
];

/// Return whether `node` is a terminal SQL leaf production with zero AST children.
const fn is_leaf_node(node: Node) -> Flag {
    if matches!(
        node,
        Node::Wildcard
            | Node::TableAlias
            | Node::ColumnAlias
            | Node::ColumnRef
            | Node::DataType
            | Node::NumberLit
            | Node::StringLit
            | Node::BooleanLit
            | Node::NullLit
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Builds the SQL grammar vocabulary under the worker's instruments.
#[derive(Clone, Debug)]
pub(super) struct SyntaxService<I, F> {
    /// Worker recorder.
    instruments: I,
    /// Ordered SQL field vocabulary service.
    fields: F,
}

impl<I, F> SyntaxService<I, F>
where
    I: Instruments,
    F: FieldsServicePort,
{
    /// Bind worker instruments and field vocabulary once.
    pub(super) const fn new(instruments: I, fields: F) -> Self {
        Self {
            instruments,
            fields,
        }
    }
}

impl<I, F> SyntaxServicePort for SyntaxService<I, F>
where
    I: Instruments,
    F: FieldsServicePort,
{
    fn vocabulary(&self) -> WalkVocabulary {
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || WalkVocabulary {
                grammar: grammar(),
                roots: vec![<&str>::from(Node::Script).into()],
                node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
                kinds: kind_names(&self.instruments),
                fields: self.fields.names(),
                fixed: FixedNames(
                    SQL_FIXED_OPERATORS
                        .iter()
                        .copied()
                        .map(NameText::from)
                        .collect(),
                ),
            })
    }
}

/// Contiguous kind-code range covering every SQL lexical token and extra kind.
const LEXICAL_KINDS: KindRange = KindRange {
    start: KindBits(ryo_language::kinds!(@count Node)),
    end: KindBits(
        ryo_language::kinds!(@count Node)
            + ryo_language::kinds!(@count Token)
            + ryo_language::kinds!(@count Extra),
    ),
};

/// Map one SQL `Node` to its dense vocabulary `KindBits`.
#[inline]
const fn node_bits(node: Node) -> KindBits {
    types::kind_bits(Kind::Node(node))
}

/// Direct child AST kinds permitted under `node`.
fn direct_children(node: Node, all_non_root: &[Node]) -> &[Node] {
    match node {
        Node::Script => STMT_NODES,
        Node::Query => &[
            Node::WithClause,
            Node::Select,
            Node::SetOperation,
            Node::Values,
            Node::Query,
            Node::OrderByClause,
            Node::LimitClause,
            Node::InsertStmt,
            Node::UpdateStmt,
            Node::DeleteStmt,
            Node::OtherStmt,
        ],
        Node::WithClause => &[Node::Cte],
        Node::Cte => &[Node::TableAlias, Node::Query],
        Node::Select => &[
            Node::SelectItem,
            Node::FromClause,
            Node::WhereClause,
            Node::GroupByClause,
            Node::HavingClause,
        ],
        Node::SetOperation => &[Node::Select, Node::SetOperation, Node::Values, Node::Query],
        Node::FromClause => &[Node::TableWithJoins],
        Node::TableWithJoins => &[Node::TableRef, Node::DerivedTable, Node::Join],
        Node::DerivedTable => &[Node::Query, Node::TableAlias],
        Node::Join => &[
            Node::TableRef,
            Node::DerivedTable,
            Node::TableWithJoins,
            Node::JoinOn,
            Node::JoinUsing,
        ],
        Node::JoinUsing => &[Node::ColumnRef],
        Node::OrderByClause => &[Node::OrderByItem],
        Node::SubqueryExpr | Node::ExistsExpr => &[Node::Query],
        Node::Values
        | Node::JoinOn
        | Node::WhereClause
        | Node::GroupByClause
        | Node::HavingClause
        | Node::OrderByItem
        | Node::OffsetClause
        | Node::BinaryExpr
        | Node::UnaryExpr
        | Node::IsNullExpr
        | Node::BetweenExpr
        | Node::InListExpr
        | Node::WhenBranch
        | Node::ElseBranch
        | Node::NestedExpr
        | Node::OtherExpr => EXPR_NODES,
        Node::TableRef
        | Node::SelectItem
        | Node::LimitClause
        | Node::CaseExpr
        | Node::CastExpr
        | Node::FunctionCall
        | Node::WindowSpec
        | Node::InSubqueryExpr
        | Node::InsertStmt
        | Node::UpdateStmt
        | Node::DeleteStmt
        | Node::CreateTableStmt
        | Node::CreateViewStmt
        | Node::AlterTableStmt
        | Node::OtherStmt => all_non_root,
        Node::Wildcard
        | Node::TableAlias
        | Node::ColumnAlias
        | Node::ColumnRef
        | Node::DataType
        | Node::NumberLit
        | Node::StringLit
        | Node::BooleanLit
        | Node::NullLit => &[],
    }
}

/// Exact static production closures derived from ISO/IEC 9075 SQL/Foundation.
fn grammar() -> Vec<GrammarClosure> {
    let all_non_root: Vec<Node> = Node::iter().filter(|&node| node != Node::Script).collect();
    let mut rows = Vec::with_capacity(Node::iter().count());
    for node in Node::iter() {
        if is_leaf_node(node) == Flag::Raised {
            rows.push(leaf_closure_row(node_bits(node), LEXICAL_KINDS));
            continue;
        }
        let direct = direct_children(node, &all_non_root);
        let descendants: &[Node] = if node == Node::JoinUsing {
            &[Node::ColumnRef]
        } else {
            &all_non_root
        };
        rows.push(closure_row(
            node_bits(node),
            direct,
            descendants,
            LEXICAL_KINDS,
        ));
    }
    rows
}

/// Build one non-leaf grammar closure row from node slices and the shared lexical range.
fn closure_row(
    root: KindBits,
    children: &[Node],
    descendants: &[Node],
    lexical: KindRange,
) -> GrammarClosure {
    let child_bits: Vec<KindBits> = children.iter().copied().map(node_bits).collect();
    let desc_bits: Vec<KindBits> = descendants.iter().copied().map(node_bits).collect();
    BuiltGrammarClosure::from(ClosureRowSpec {
        root,
        children: &child_bits,
        descendants: &desc_bits,
        lexical,
    })
    .0
}

/// Build one leaf grammar closure row over the shared lexical range.
fn leaf_closure_row(root: KindBits, lexical: KindRange) -> GrammarClosure {
    BuiltGrammarClosure::from(LeafClosureSpec { root, lexical }).0
}
