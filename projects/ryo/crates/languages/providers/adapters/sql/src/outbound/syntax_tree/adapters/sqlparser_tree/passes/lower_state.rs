//! Leaf iterative worklist step types, value stack, and cursor shared across all SQL lowering passes.

use super::super::types::{
    CastFormatPresence, DecodedRange, LowerError, SqlLabel, SqlNode, StackBase, StackCount,
    TokenLookback,
};
use super::builder::SqlLowerCtx;
use crate::domain::fields::types::Role;
use ryo_language::{ByteSpan, Offset};
use sqlparser::ast::{
    BinaryOperator, CaseWhen, CastKind, Cte, DataType, Expr as Ex, Fetch, FunctionArg, GroupByExpr,
    Ident, InTarget, Join, LimitClause, NamedWindowDefinition, OrderBy, OrderByExpr, Query, Select,
    SelectItem, SetExpr, SetOperator, SetQuantifier, ShowStatementFilter, Statement, TableAlias,
    TableFactor, TableWithJoins, UnaryOperator, WindowType, With,
};

/// Closed optional SQL expression reference for `CASE`, `SUBSTRING`, `TRIM`, `LIKE`, and `OVERLAY`.
#[derive(Clone, Copy)]
pub(super) enum OptionalExpr<'a> {
    /// Expression is omitted.
    Absent,
    /// Expression is present.
    Present(&'a Ex),
}

/// Closed optional expression slice avoiding bare `Option` in production signatures.
#[derive(Clone, Copy)]
pub(super) enum OptionalExprSlice<'a> {
    /// Slice is omitted.
    Absent,
    /// Slice is present.
    Present(&'a [Ex]),
}

/// Whether a predicate (`IS [NOT] NULL`, `[NOT] EXISTS`) carries a `NOT` modifier.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Negation {
    /// Positive form (`IS NULL`, `EXISTS`).
    Positive,
    /// Negated form (`IS NOT NULL`, `NOT EXISTS`).
    Negated,
}

/// Whether a `WindowSpec` scheduled an `ORDER BY` node onto `driver.results`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OrderByPresence {
    /// Window specification has no `ORDER BY` list.
    Absent,
    /// Window specification pushed one `OrderByClause` atop its partition expressions.
    Present,
}

/// Origin context of a lowered `WindowSpec` (`OVER (...)` vs `WINDOW w AS (...)`).
#[derive(Clone, Copy)]
pub(super) enum WindowOrigin {
    /// Inline `OVER (...)` specification attached to a function call.
    Over {
        /// Byte offset immediately after the function call's closing `)`.
        after: Offset,
    },
    /// Named `WINDOW w AS (...)` definition attached to a `SELECT` clause.
    Named {
        /// Span of the window identifier `w`.
        name_span: ByteSpan,
        /// Interned window name in `decoded_text`.
        name: DecodedRange,
    },
}

/// Borrowed components of a SQL `CASE` expression for worklist lowering.
pub(super) struct CaseSpec<'a> {
    /// Span of the leading `CASE` keyword.
    pub(super) case_span: ByteSpan,
    /// Span of the closing `END` keyword.
    pub(super) end_span: ByteSpan,
    /// Optional `CASE <operand>` expression.
    pub(super) operand: OptionalExpr<'a>,
    /// `WHEN ... THEN ...` branches in source order.
    pub(super) conditions: &'a [CaseWhen],
    /// Optional `ELSE <expr>` result.
    pub(super) else_result: OptionalExpr<'a>,
}

/// Whether a `Join` scheduled a `JoinConstraint::On` expression onto the driver value stack.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum JoinOnPresence {
    /// No `ON` condition expression was pushed onto `results`.
    Absent,
    /// One `ON` condition expression sits above the join relation on `results`.
    Present,
}

/// Closed optional `TableAlias` reference for derived table and nested join finalization.
#[derive(Clone, Copy)]
pub(super) enum OptionalTableAlias<'a> {
    /// Table alias is omitted.
    Absent,
    /// Table alias is present.
    Present(&'a TableAlias),
}

/// Trailing alias metadata attached to a `SelectItem` after its operand expression is lowered.
#[derive(Clone, Copy)]
pub(super) enum SelectItemTail<'a> {
    /// Unnamed projection expression with no alias.
    None,
    /// Single `AS alias` or bare `alias`.
    Alias(&'a Ident),
    /// Multi-alias projection expression.
    Aliases(&'a [Ident]),
}

/// Keyword spelling variant for a SQL `VALUES` / `VALUE` table constructor.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ValueKeywordForm {
    /// Standard plural `VALUES (...)`.
    Values,
    /// MySQL singular `VALUE (...)`.
    Value,
}

/// Closed optional `ShowStatementFilter` reference avoiding bare `Option` in production signatures.
#[derive(Clone, Copy)]
pub(super) enum ShowFilterRef<'a> {
    /// No filter clause present.
    Absent,
    /// Present `SHOW` filter clause.
    Present(&'a ShowStatementFilter),
}

/// Pending work item for iterative SQL expression lowering on `LowerDriver`.
#[derive(Clone, Copy)]
pub(super) enum ExprStep<'a> {
    /// Lower an `Expr` under `role` and push the resulting `SqlNode` onto `results`.
    EnterExpr(&'a Ex, Role),
    /// Extend `node`'s span across an ordered sequence of immediately following keywords.
    ExtendKeywords {
        /// Pre-allocated node whose children have already unioned their spans.
        node: SqlNode,
        /// Ordered trailing keywords to union into `node`.
        keywords: &'static [SqlLabel],
    },
    /// Finalize `Expr::BinaryOp` from two operands on `results`.
    FinishBinary {
        /// Binary operator from the source AST.
        op: &'a BinaryOperator,
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Finalize `Expr::UnaryOp` from one operand on `results`.
    FinishUnary {
        /// Unary operator from the source AST.
        op: UnaryOperator,
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Finalize `IS NULL` / `IS NOT NULL` from one operand on `results`.
    FinishIsNull {
        /// Structural role of the resulting node.
        role: Role,
        /// Canonical `is-null` or `is-not-null` label.
        label: SqlLabel,
        /// Whether `NOT` appears between `IS` and `NULL`.
        negation: Negation,
    },
    /// Finalize `BETWEEN low AND high` from three operands on `results`.
    FinishBetween {
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Dispatch `Expr::In` after its target expression has been lowered onto `results`.
    FinishInTarget {
        /// Right-hand `IN` target.
        in_target: &'a InTarget,
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Finalize `IN (SELECT ...)` after its subquery has been lowered onto `results`.
    FinishInSubquery {
        /// Already-lowered LHS target operand.
        target_node: SqlNode,
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Finalize `IN UNNEST(expr)` after its unnest argument has been lowered onto `results`.
    FinishInUnnest {
        /// Already-lowered LHS target operand.
        target_node: SqlNode,
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Finalize `EXISTS (SELECT ...)` after its subquery has been lowered onto `results`.
    FinishExists {
        /// Structural role of the resulting node.
        role: Role,
        /// Whether `NOT EXISTS` was written.
        negation: Negation,
    },
    /// Finalize scalar `(SELECT ...)` subquery after its query has been lowered onto `results`.
    FinishSubquery {
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Finalize one `WHEN cond THEN result` branch from two operands on `results`.
    FinishWhenBranch,
    /// Finalize an `ELSE result` branch from one operand on `results`.
    FinishElseBranch,
    /// Finalize `CAST(expr AS type)` or `expr::type` from one operand on `results`.
    FinishCast {
        /// Cast syntax variant.
        kind: &'a CastKind,
        /// Target SQL data type.
        data_type: &'a DataType,
        /// Whether a `FORMAT` clause follows `data_type`.
        has_format: CastFormatPresence,
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Finalize a parenthesized `Expr::Nested` from one operand on `results`.
    FinishNested {
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Lower one `FunctionArg` and attach it to `func_node`.
    EnterFunctionArg {
        /// Pre-allocated `Node::FunctionCall` (or parent `TableRef`).
        func_node: SqlNode,
        /// Borrowed function argument AST item.
        arg: &'a FunctionArg,
    },
    /// Expand a node's span to cover an immediately following `)` token when present.
    FinishRparen {
        /// Pre-allocated parent node (`FunctionCall` or `InListExpr`).
        node: SqlNode,
    },
    /// Lower an `OVER (...)` window specification and attach it to `func_node`.
    EnterWindow {
        /// Pre-allocated `Node::FunctionCall`.
        func_node: SqlNode,
        /// Borrowed window specification.
        window: &'a WindowType,
    },
    /// Lower a `SELECT ... WINDOW w AS (...)` named window definition and attach it to `select_node`.
    EnterNamedWindow {
        /// Pre-allocated `Node::Select`.
        select_node: SqlNode,
        /// Borrowed named window definition.
        def: &'a NamedWindowDefinition,
    },
    /// Finalize a `WindowSpec` after its partition, order, and frame bound expressions lowered.
    FinishWindowSpec {
        /// Pre-allocated parent node (`FunctionCall` or `Select`).
        parent_node: SqlNode,
        /// Whether this spec came from `OVER (...)` or `WINDOW w AS (...)`.
        origin: WindowOrigin,
        /// Number of lowered `PARTITION BY` expressions on `results`.
        part_count: StackCount,
        /// Whether an `ORDER BY` clause node sits atop `results`.
        order_by: OrderByPresence,
        /// Number of lowered `WindowFrame` boundary expressions (`0..=2`) on `results`.
        frame_count: StackCount,
    },
}

/// Pending work item for iterative `FROM`, `TableWithJoins`, `TableFactor`, and `Join` lowering.
#[derive(Clone, Copy)]
pub(super) enum FromStep<'a> {
    /// Lower a `FROM table_with_joins, ...` clause and push its `SqlNode` onto `results`.
    EnterFrom(&'a [TableWithJoins]),
    /// Allocate `Node::FromClause` from `count` lowered `TableWithJoins` children on `results`.
    FinishFrom {
        /// Number of lowered `TableWithJoins` items on `results`.
        count: StackCount,
    },
    /// Lower one `TableWithJoins` subtree and push its `SqlNode` onto `results`.
    EnterTwj(&'a TableWithJoins),
    /// Allocate `Node::TableWithJoins` from `1 + join_count` lowered children on `results`.
    FinishTwj {
        /// Number of `Join` children following the primary relation.
        join_count: StackCount,
    },
    /// Lower one `TableFactor` with `role` and push its `SqlNode` onto `results`.
    EnterFactor(&'a TableFactor, Role),
    /// Finalize a `TableFactor::Derived` from its lowered subquery on `results`.
    FinishDerived {
        /// Structural role assigned to the `DerivedTable` node.
        role: Role,
        /// Optional trailing table alias on the derived table.
        alias: OptionalTableAlias<'a>,
    },
    /// Finalize a `TableFactor::NestedJoin` by updating its role and attaching an optional alias.
    FinishNestedJoin {
        /// Structural role assigned to the nested `TableWithJoins` node.
        role: Role,
        /// Optional trailing table alias on the parenthesized join.
        alias: OptionalTableAlias<'a>,
    },
    /// Lower one `Join` clause and push its `SqlNode` onto `results`.
    EnterJoin(&'a Join),
    /// Finalize a `Join` after its relation (and optional `ON` condition) has been lowered.
    FinishJoin {
        /// Borrowed `Join` AST item.
        join: &'a Join,
        /// Whether an `ON` condition sits atop `results` above the join relation.
        on: JoinOnPresence,
    },
}

/// Pending work item for iterative `Query`, `With`, `Cte`, `SetExpr`, `Select`, and `SelectItem` lowering.
#[derive(Clone, Copy)]
pub(super) enum QueryStep<'a> {
    /// Lower a `Query` node under `role` and push its `SqlNode` onto `results`.
    EnterQuery(&'a Query, Role),
    /// Lower a trailing `FETCH` clause and attach it onto `parent`.
    EnterFetch {
        /// Pre-allocated `Node::Query` record.
        parent: SqlNode,
        /// Borrowed `Fetch` AST item.
        fetch: &'a Fetch,
    },
    /// Anchor a `FETCH` clause's leading `FETCH` keyword after its optional quantity lowers.
    FinishFetch {
        /// Pre-allocated `Node::LimitClause` representing `FETCH`.
        limit_node: SqlNode,
    },
    /// Lower a `WITH` clause and push its `SqlNode` onto `results`.
    EnterWith(&'a With),
    /// Lower one `Cte` and attach it to `with_node`.
    EnterCte {
        /// Pre-allocated `Node::WithClause`.
        with_node: SqlNode,
        /// Borrowed `Cte` AST item.
        cte: &'a Cte,
    },
    /// Lower a `SetExpr` subtree under `role` and push its `SqlNode` onto `results`.
    EnterSetExpr(&'a SetExpr, Role),
    /// Lower a standalone `Select` subtree under `role` and push its `SqlNode` onto `results`.
    EnterSelect(&'a Select, Role),
    /// Anchor the `VALUES` keyword and trailing `)` on a lowered `Node::Values`.
    FinishValues {
        /// Pre-allocated `Node::Values` whose row expressions are already attached.
        values_node: SqlNode,
        /// Whether the singular `VALUE` keyword was used instead of `VALUES`.
        value_keyword: ValueKeywordForm,
    },
    /// Update the field `role` of the top `results` node (used for `SetExpr` DML bodies).
    SetTopRole(Role),
    /// Expand the top `results` node's span to wrap immediately surrounding parentheses.
    WrapParens,
    /// Combine the two lowered child nodes on `results` into a `Node::SetOperation`.
    CombineSetOp {
        /// Binary set operator.
        op: SetOperator,
        /// Quantifier (`ALL`, `DISTINCT`, etc.).
        quantifier: SetQuantifier,
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Expand `select_node`'s span to cover a trailing projection comma when present.
    FinishSelectProjection {
        /// Pre-allocated `Node::Select` record whose current children are its projection items.
        select_node: SqlNode,
        /// Exclusive end offset of the leading `SELECT` keyword token.
        sel_tok_end: Offset,
    },
    /// Lower one `SelectItem` in a `SELECT` projection list.
    EnterSelectItem(&'a SelectItem),
    /// Wrap a lowered projection operand expression into `Node::SelectItem` with optional aliases.
    FinishSelectItem(SelectItemTail<'a>),
    /// Attach a lowered `expr.*` operand alongside its wildcard leaf inside `Node::SelectItem`.
    FinishExprWildcardItem {
        /// Trailing `.*` wildcard token span.
        wildcard_span: ByteSpan,
    },
}

/// Pending work item for iterative SQL clause lowering on `LowerDriver`.
#[derive(Clone, Copy)]
pub(super) enum ClauseStep<'a> {
    /// Finalize `WHERE <cond>` from the top lowered condition on `results`.
    FinishWhere,
    /// Finalize `HAVING <cond>` from the top lowered condition on `results`.
    FinishHaving,
    /// Lower a `GROUP BY` clause and push its `SqlNode` onto `results`.
    EnterGroupBy(&'a GroupByExpr),
    /// Finalize `GROUP BY expr, ...` from `count` lowered expressions on `results`.
    FinishGroupBy {
        /// Number of lowered grouping expressions on `results`.
        count: StackCount,
    },
    /// Lower an `ORDER BY` clause and push its `SqlNode` onto `results`.
    EnterOrderBy(&'a OrderBy),
    /// Lower a list of `OrderByExpr` items into `Node::OrderByClause` on `results`.
    EnterOrderByList(&'a [OrderByExpr]),
    /// Finalize one `OrderByItem` from its lowered operand expression on `results`.
    FinishOrderByItem(&'a OrderByExpr),
    /// Finalize `ORDER BY item, ...` from `count` lowered `OrderByItem` nodes on `results`.
    FinishOrderByList {
        /// Number of lowered `OrderByItem` children on `results`.
        count: StackCount,
    },
    /// Lower a `LIMIT` / `OFFSET` clause and push its `SqlNode` onto `results`.
    EnterLimit(&'a LimitClause),
    /// Attach the lowered `LIMIT` expression onto `parent` and anchor the `LIMIT` keyword span.
    AttachLimitExpr {
        /// Pre-allocated `Node::LimitClause`.
        parent: SqlNode,
    },
    /// Finalize `OFFSET <expr>` from its lowered expression on `results`.
    FinishOffsetClause,
    /// Finalize MySQL-style `LIMIT offset, limit` from two lowered expressions on `results`.
    FinishOffsetCommaLimit {
        /// Pre-allocated `Node::LimitClause`.
        node: SqlNode,
    },
}

/// Unified pending work item across statement, query, clause, FROM/JOIN, and expression lowering.
pub(super) enum LowerStep<'a> {
    /// Pop one lowered child from `results`, union its span into `parent`, and attach it.
    AttachAndUnion {
        /// Pre-allocated parent node receiving the lowered child.
        parent: SqlNode,
    },
    /// Pop one lowered child from `results` and attach it to `parent` without changing `parent`'s span.
    AttachOnly {
        /// Pre-allocated parent node receiving the lowered child.
        parent: SqlNode,
    },
    /// Anchor a statement node's leading prefix keyword or keyword-only span after its children lower.
    FinishStmtPrefix {
        /// Pre-allocated statement node receiving its anchored span.
        node: SqlNode,
        /// Leading SQL keyword expected at the statement start.
        keyword: SqlLabel,
        /// Maximum significant tokens to look back from the first child span.
        lookback: TokenLookback,
    },
    /// Push a pre-allocated node onto `results` once all scheduled children have been attached.
    EmitNode(SqlNode),
    /// Lower one top-level SQL `Statement` and push its resulting `SqlNode` onto `results`.
    EnterStatement(&'a Statement),
    /// Execute one query, CTE, `SetExpr`, `Select`, or `SelectItem` step.
    Query(QueryStep<'a>),
    /// Execute one `WHERE`, `HAVING`, `GROUP BY`, `ORDER BY`, or `LIMIT`/`OFFSET` clause step.
    Clause(ClauseStep<'a>),
    /// Execute one `FROM`, `TableWithJoins`, `TableFactor`, or `Join` step.
    From(FromStep<'a>),
    /// Execute one SQL expression, function call, `CASE`, `CAST`, or window step.
    Expr(ExprStep<'a>),
}

/// Cohesive lowering cursor pairing the arena builder context and iterative worklist driver.
pub(super) struct Lowerer<'a, 'ctx, 'src> {
    /// Mutable lowering context owning the SQL tree arena and source.
    pub(super) ctx: &'ctx mut SqlLowerCtx<'src>,
    /// Shared iterative worklist and value stack.
    pub(super) driver: &'ctx mut LowerDriver<'a>,
}

/// Explicit iterative worklist and value stack driving all SQL lowering with zero native recursion.
pub(super) struct LowerDriver<'a> {
    /// LIFO worklist of pending lowering steps across all SQL AST constructs.
    pub(super) stack: Vec<LowerStep<'a>>,
    /// Value stack of lowered `SqlNode` handles awaiting parent assembly.
    pub(super) results: Vec<SqlNode>,
}

impl<'a> LowerDriver<'a> {
    /// Create an empty iterative lowering driver.
    pub(super) const fn new() -> Self {
        Self {
            stack: Vec::new(),
            results: Vec::new(),
        }
    }

    /// Push one pending step onto the worklist stack.
    #[inline]
    pub(super) fn push_step(&mut self, step: LowerStep<'a>) {
        self.stack.push(step);
    }

    /// Push one lowered node handle onto the value stack.
    #[inline]
    pub(super) fn push_node(&mut self, node: SqlNode) {
        self.results.push(node);
    }

    /// Pop the top lowered node handle from the value stack, failing loudly if empty.
    #[inline]
    pub(super) fn pop_node(&mut self) -> Result<SqlNode, LowerError> {
        self.results.pop().ok_or(LowerError::EmptyValueStack)
    }

    /// Borrow the top lowered node handle on the value stack without popping it.
    #[inline]
    pub(super) fn top_node(&self) -> Result<SqlNode, LowerError> {
        self.results
            .last()
            .copied()
            .ok_or(LowerError::EmptyValueStack)
    }

    /// Compute the starting index of the top `count` lowered nodes on `results`, failing if underflowing.
    #[inline]
    pub(super) fn checked_base(&self, count: StackCount) -> Result<StackBase, LowerError> {
        self.results
            .len()
            .checked_sub(count.0)
            .map(StackBase)
            .ok_or(LowerError::EmptyValueStack)
    }

    /// Truncate the value stack to `base` and release excess capacity above a bounded watermark.
    #[inline]
    pub(super) fn truncate_results(&mut self, base: StackBase) {
        self.results.truncate(base.0);
        if self.results.capacity() > 256_usize && self.results.len() <= 64_usize {
            self.results.shrink_to(256_usize);
        }
    }
}
