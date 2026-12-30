//! Closed SQL AST production kinds in kebab-case.

/// Concrete structural production of a SQL script.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    strum::EnumIter,
    strum::IntoStaticStr,
    strum::FromRepr,
    strum::EnumCount,
)]
#[strum(serialize_all = "kebab-case")]
#[repr(u16)]
pub(crate) enum Node {
    /// Root SQL script containing zero or more statements.
    Script,
    /// Query statement or subquery (`[WITH ...] body [ORDER BY ...] [LIMIT ...]`).
    Query,
    /// Common-table-expression `WITH [RECURSIVE]` clause.
    WithClause,
    /// Single common-table-expression definition (`name AS (query)`).
    Cte,
    /// `SELECT` query specification.
    Select,
    /// Single item in a `SELECT` projection list.
    SelectItem,
    /// Unqualified `*` or qualified `table.*` projection wildcard.
    Wildcard,
    /// Set operation (`UNION`, `INTERSECT`, `EXCEPT`).
    SetOperation,
    /// `VALUES (...), (...)` row-constructor query body.
    Values,
    /// `FROM` table-expression clause.
    FromClause,
    /// Table factor paired with zero or more `JOIN` clauses.
    TableWithJoins,
    /// Named table, view, or CTE reference in a `FROM` or `JOIN` clause.
    TableRef,
    /// Derived table subquery (`(SELECT ...) [AS alias]`) in a `FROM` or `JOIN` clause.
    DerivedTable,
    /// `JOIN` clause linking a relation with an optional `ON` or `USING` constraint.
    Join,
    /// `ON <condition>` join constraint.
    JoinOn,
    /// `USING (<column>, ...)` join constraint.
    JoinUsing,
    /// `WHERE <condition>` filter clause.
    WhereClause,
    /// `GROUP BY <expr>, ...` grouping clause.
    GroupByClause,
    /// `HAVING <condition>` post-aggregation filter clause.
    HavingClause,
    /// `ORDER BY <item>, ...` ordering clause.
    OrderByClause,
    /// Single sort-key specification (`expr [ASC|DESC] [NULLS FIRST|LAST]`).
    OrderByItem,
    /// `LIMIT` or `FETCH` row-limit clause.
    LimitClause,
    /// `OFFSET` row-skip clause.
    OffsetClause,
    /// Table alias (`[AS] name [(cols)]`).
    TableAlias,
    /// Column alias (`[AS] name`).
    ColumnAlias,
    /// `INSERT` DML statement.
    InsertStmt,
    /// `UPDATE` DML statement.
    UpdateStmt,
    /// `DELETE` DML statement.
    DeleteStmt,
    /// `CREATE TABLE` DDL statement.
    CreateTableStmt,
    /// `CREATE VIEW` DDL statement.
    CreateViewStmt,
    /// `ALTER TABLE` DDL statement.
    AlterTableStmt,
    /// Any other SQL statement (`DROP`, `CREATE INDEX`, `GRANT`, `SET`, etc.).
    OtherStmt,
    /// Binary operator expression (`left op right`).
    BinaryExpr,
    /// Unary operator expression (`op operand`).
    UnaryExpr,
    /// `IS [NOT] NULL` predicate expression.
    IsNullExpr,
    /// `[NOT] BETWEEN low AND high` predicate expression.
    BetweenExpr,
    /// `[NOT] IN (expr, ...)` membership expression.
    InListExpr,
    /// `[NOT] IN (query)` subquery membership expression.
    InSubqueryExpr,
    /// `[NOT] EXISTS (query)` existential predicate expression.
    ExistsExpr,
    /// `CASE [operand] WHEN ... THEN ... [ELSE ...] END` conditional expression.
    CaseExpr,
    /// Single `WHEN <condition> THEN <result>` branch inside `CASE`.
    WhenBranch,
    /// `ELSE <result>` fallback branch inside `CASE`.
    ElseBranch,
    /// Explicit type conversion (`CAST(expr AS type)` or `expr::type`).
    CastExpr,
    /// Scalar, aggregate, or window function invocation.
    FunctionCall,
    /// `OVER (...)` window specification attached to a function call.
    WindowSpec,
    /// Expression subquery (`(query)`).
    SubqueryExpr,
    /// Parenthesized expression (`(expr)`).
    NestedExpr,
    /// Unqualified or qualified column identifier reference.
    ColumnRef,
    /// SQL data type specification.
    DataType,
    /// Numeric literal expression.
    NumberLit,
    /// String literal expression.
    StringLit,
    /// Boolean literal expression (`TRUE` / `FALSE`).
    BooleanLit,
    /// `NULL` literal expression.
    NullLit,
    /// Other SQL value expression (array, tuple, interval, typed string, etc.).
    OtherExpr,
}
