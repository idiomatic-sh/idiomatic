//! Leaf worklist item type shared across all iterative SQL AST dismantlers.

use sqlparser::ast::{
    DataType, Expr, Function, FunctionArg, OrderByExpr, Query, Select, SelectItem, SetExpr,
    Statement, TableFactor, TableWithJoins,
};

/// Compact single-pointer worklist item for iterative SQL AST dismantling.
pub(super) enum DismantleItem {
    /// Owned top-level or nested `Statement`.
    Statement(Box<Statement>),
    /// Owned `Query` subtree.
    Query(Box<Query>),
    /// Owned `SetExpr` subtree.
    SetExpr(Box<SetExpr>),
    /// Owned `Select` subtree.
    Select(Box<Select>),
    /// Owned `TableWithJoins` subtree.
    TableWithJoins(Box<TableWithJoins>),
    /// Owned `TableFactor` subtree.
    TableFactor(Box<TableFactor>),
    /// Owned `Expr` subtree.
    Expr(Box<Expr>),
    /// Owned `DataType` subtree.
    DataType(Box<DataType>),
    /// Owned `Function` subtree.
    Function(Box<Function>),
    /// Owned `FunctionArg` subtree.
    FunctionArg(Box<FunctionArg>),
    /// Owned `OrderByExpr` subtree.
    OrderByExpr(Box<OrderByExpr>),
    /// Owned `SelectItem` subtree.
    SelectItem(Box<SelectItem>),
}
