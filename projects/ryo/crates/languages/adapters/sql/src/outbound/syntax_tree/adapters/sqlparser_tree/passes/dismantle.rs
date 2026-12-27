//! Explicit iterative SQL AST dismantler preventing recursive `Drop` stack overflows.
//!
//! `sqlparser::ast` owns deeply nested `Box<Query>`, `Box<SetExpr>`, `Box<Select>`, `Box<Expr>`,
//! `Box<TableFactor>`, `Box<TableWithJoins>`, and `Box<Statement>` chains whose derived `Drop`
//! recurses linearly with AST depth. Dismantling owned statements via an explicit heap worklist
//! ensures destruction runs in O(1) native stack space.

use super::dismantle_expr;
use sqlparser::ast::{
    Delete, Expr, ExprWithAlias, FromTable, Function, FunctionArg, FunctionArgExpr,
    FunctionArguments, GroupByExpr, Insert, JoinConstraint, JoinOperator, LimitClause, Measure,
    OrderByExpr, OrderByKind, PivotValueSource, Query, Select, SelectItem,
    SelectItemQualifiedWildcardKind, SetExpr, Statement, SymbolDefinition, TableFactor,
    TableObject, TableWithJoins, Update, UpdateTableFromKind, WindowType, XmlNamespaceDefinition,
    XmlPassingClause,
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
    /// Owned `Function` subtree.
    Function(Box<Function>),
    /// Owned `FunctionArg` subtree.
    FunctionArg(Box<FunctionArg>),
    /// Owned `OrderByExpr` subtree.
    OrderByExpr(Box<OrderByExpr>),
    /// Owned `SelectItem` subtree.
    SelectItem(Box<SelectItem>),
}

/// Iteratively dismantle and drop all owned `statements` using O(1) native stack space.
pub(in super::super) fn dismantle_statements(statements: Vec<Statement>) {
    let mut worklist = Vec::with_capacity(statements.len());
    for stmt in statements {
        worklist.push(DismantleItem::Statement(Box::new(stmt)));
    }
    while let Some(item) = worklist.pop() {
        match item {
            DismantleItem::Statement(stmt) => dismantle_statement(*stmt, &mut worklist),
            DismantleItem::Query(query) => dismantle_query(*query, &mut worklist),
            DismantleItem::SetExpr(set_expr) => dismantle_set_expr(*set_expr, &mut worklist),
            DismantleItem::Select(select) => dismantle_select(*select, &mut worklist),
            DismantleItem::TableWithJoins(twj) => dismantle_twj(*twj, &mut worklist),
            DismantleItem::TableFactor(factor) => dismantle_table_factor(*factor, &mut worklist),
            DismantleItem::Expr(expr) => dismantle_expr::dismantle_expr(*expr, &mut worklist),
            DismantleItem::Function(func) => dismantle_function(*func, &mut worklist),
            DismantleItem::FunctionArg(arg) => dismantle_function_arg(*arg, &mut worklist),
            DismantleItem::OrderByExpr(order) => {
                worklist.push(DismantleItem::Expr(Box::new(order.expr)));
            }
            DismantleItem::SelectItem(sel_item) => dismantle_select_item(*sel_item, &mut worklist),
        }
    }
}

/// Push nested AST children of one `Statement` onto `worklist`.
fn dismantle_statement(stmt: Statement, worklist: &mut Vec<DismantleItem>) {
    if let Statement::Query(query) = stmt {
        worklist.push(DismantleItem::Query(query));
    } else if let Statement::Insert(insert) = stmt {
        dismantle_insert(insert, worklist);
    } else if let Statement::Update(update) = stmt {
        dismantle_update(update, worklist);
    } else if let Statement::Delete(delete) = stmt {
        dismantle_delete(delete, worklist);
    } else if let Statement::CreateTable(table) = stmt {
        if let Some(query) = table.query {
            worklist.push(DismantleItem::Query(query));
        }
    } else if let Statement::CreateView(view) = stmt {
        worklist.push(DismantleItem::Query(view.query));
    } else if let Statement::Explain { statement, .. } | Statement::Prepare { statement, .. } = stmt
    {
        worklist.push(DismantleItem::Statement(statement));
    } else if let Statement::StartTransaction { statements, .. } = stmt {
        for inner in statements {
            worklist.push(DismantleItem::Statement(Box::new(inner)));
        }
    } else if let Statement::Directory { source, .. } = stmt {
        worklist.push(DismantleItem::Query(source));
    } else if let Statement::CopyIntoSnowflake {
        from_query,
        partition,
        ..
    } = stmt
    {
        if let Some(query) = from_query {
            worklist.push(DismantleItem::Query(query));
        }
        if let Some(expr) = partition {
            worklist.push(DismantleItem::Expr(expr));
        }
    } else if let Statement::Cache { query, .. } | Statement::Unload { query, .. } = stmt {
        if let Some(inner_query) = query {
            worklist.push(DismantleItem::Query(inner_query));
        }
    } else if let Statement::Assert {
        condition, message, ..
    } = stmt
    {
        worklist.push(DismantleItem::Expr(Box::new(condition)));
        if let Some(msg) = message {
            worklist.push(DismantleItem::Expr(Box::new(msg)));
        }
    } else if let Statement::Call(func) = stmt {
        worklist.push(DismantleItem::Function(Box::new(func)));
    } else if let Statement::Execute {
        parameters, using, ..
    } = stmt
    {
        for expr in parameters {
            worklist.push(DismantleItem::Expr(Box::new(expr)));
        }
        for item in using {
            worklist.push(DismantleItem::Expr(Box::new(item.expr)));
        }
    } else if let Statement::RaisError {
        message,
        severity,
        state,
        arguments,
        ..
    } = stmt
    {
        worklist.push(DismantleItem::Expr(message));
        worklist.push(DismantleItem::Expr(severity));
        worklist.push(DismantleItem::Expr(state));
        for arg in arguments {
            worklist.push(DismantleItem::Expr(Box::new(arg)));
        }
    } else {
        // Shallow DDL/DCL statement variants drop in O(1) stack.
    }
}

/// Push nested AST children of an `Insert` statement onto `worklist`.
fn dismantle_insert(insert: Insert, worklist: &mut Vec<DismantleItem>) {
    match insert.table {
        TableObject::TableName(_) => {}
        TableObject::TableFunction(func) => worklist.push(DismantleItem::Function(Box::new(func))),
        TableObject::TableQuery(query) => worklist.push(DismantleItem::Query(query)),
    }
    if let Some(source) = insert.source {
        worklist.push(DismantleItem::Query(source));
    }
    for assign in insert.assignments {
        worklist.push(DismantleItem::Expr(Box::new(assign.value)));
    }
    if let Some(items) = insert.returning {
        for item in items {
            worklist.push(DismantleItem::SelectItem(Box::new(item)));
        }
    }
    if let Some(parts) = insert.partitioned {
        for expr in parts {
            worklist.push(DismantleItem::Expr(Box::new(expr)));
        }
    }
}

/// Push nested AST children of an `Update` statement onto `worklist`.
fn dismantle_update(update: Update, worklist: &mut Vec<DismantleItem>) {
    worklist.push(DismantleItem::TableWithJoins(Box::new(update.table)));
    for assign in update.assignments {
        worklist.push(DismantleItem::Expr(Box::new(assign.value)));
    }
    if let Some(from_kind) = update.from {
        let tables = match from_kind {
            UpdateTableFromKind::BeforeSet(list) | UpdateTableFromKind::AfterSet(list) => list,
        };
        for twj in tables {
            worklist.push(DismantleItem::TableWithJoins(Box::new(twj)));
        }
    }
    if let Some(sel) = update.selection {
        worklist.push(DismantleItem::Expr(Box::new(sel)));
    }
    if let Some(items) = update.returning {
        for item in items {
            worklist.push(DismantleItem::SelectItem(Box::new(item)));
        }
    }
    for ord in update.order_by {
        worklist.push(DismantleItem::OrderByExpr(Box::new(ord)));
    }
    if let Some(lim) = update.limit {
        worklist.push(DismantleItem::Expr(Box::new(lim)));
    }
}

/// Push nested AST children of a `Delete` statement onto `worklist`.
fn dismantle_delete(delete: Delete, worklist: &mut Vec<DismantleItem>) {
    let from_tables = match delete.from {
        FromTable::WithFromKeyword(list) | FromTable::WithoutKeyword(list) => list,
    };
    for twj in from_tables {
        worklist.push(DismantleItem::TableWithJoins(Box::new(twj)));
    }
    if let Some(using) = delete.using {
        for twj in using {
            worklist.push(DismantleItem::TableWithJoins(Box::new(twj)));
        }
    }
    if let Some(sel) = delete.selection {
        worklist.push(DismantleItem::Expr(Box::new(sel)));
    }
    if let Some(items) = delete.returning {
        for item in items {
            worklist.push(DismantleItem::SelectItem(Box::new(item)));
        }
    }
    for ord in delete.order_by {
        worklist.push(DismantleItem::OrderByExpr(Box::new(ord)));
    }
    if let Some(lim) = delete.limit {
        worklist.push(DismantleItem::Expr(Box::new(lim)));
    }
}

/// Push nested AST children of a `Query` onto `worklist`.
fn dismantle_query(query: Query, worklist: &mut Vec<DismantleItem>) {
    if let Some(with) = query.with {
        for cte in with.cte_tables {
            worklist.push(DismantleItem::Query(cte.query));
        }
    }
    worklist.push(DismantleItem::SetExpr(query.body));
    if let Some(order_by) = query.order_by
        && let OrderByKind::Expressions(exprs) = order_by.kind
    {
        for ord in exprs {
            worklist.push(DismantleItem::OrderByExpr(Box::new(ord)));
        }
    }
    if let Some(limit_clause) = query.limit_clause {
        match limit_clause {
            LimitClause::LimitOffset {
                limit,
                offset,
                limit_by,
            } => {
                if let Some(lim) = limit {
                    worklist.push(DismantleItem::Expr(Box::new(lim)));
                }
                if let Some(off) = offset {
                    worklist.push(DismantleItem::Expr(Box::new(off.value)));
                }
                for expr in limit_by {
                    worklist.push(DismantleItem::Expr(Box::new(expr)));
                }
            }
            LimitClause::OffsetCommaLimit { offset, limit } => {
                worklist.push(DismantleItem::Expr(Box::new(offset)));
                worklist.push(DismantleItem::Expr(Box::new(limit)));
            }
        }
    }
    if let Some(fetch) = query.fetch
        && let Some(qty) = fetch.quantity
    {
        worklist.push(DismantleItem::Expr(Box::new(qty)));
    }
}

/// Push nested AST children of a `SetExpr` onto `worklist`.
fn dismantle_set_expr(set_expr: SetExpr, worklist: &mut Vec<DismantleItem>) {
    match set_expr {
        SetExpr::Select(select) => worklist.push(DismantleItem::Select(select)),
        SetExpr::Query(query) => worklist.push(DismantleItem::Query(query)),
        SetExpr::SetOperation { left, right, .. } => {
            worklist.push(DismantleItem::SetExpr(left));
            worklist.push(DismantleItem::SetExpr(right));
        }
        SetExpr::Values(values) => {
            for expr in values.rows.into_iter().flat_map(|row| row.content) {
                worklist.push(DismantleItem::Expr(Box::new(expr)));
            }
        }
        SetExpr::Insert(stmt)
        | SetExpr::Update(stmt)
        | SetExpr::Delete(stmt)
        | SetExpr::Merge(stmt) => worklist.push(DismantleItem::Statement(Box::new(stmt))),
        SetExpr::Table(_) => {}
    }
}

/// Push nested AST children of a `Select` onto `worklist`.
fn dismantle_select(select: Select, worklist: &mut Vec<DismantleItem>) {
    for item in select.projection {
        worklist.push(DismantleItem::SelectItem(Box::new(item)));
    }
    for twj in select.from {
        worklist.push(DismantleItem::TableWithJoins(Box::new(twj)));
    }
    if let Some(pre) = select.prewhere {
        worklist.push(DismantleItem::Expr(Box::new(pre)));
    }
    if let Some(sel) = select.selection {
        worklist.push(DismantleItem::Expr(Box::new(sel)));
    }
    if let GroupByExpr::Expressions(exprs, _) = select.group_by {
        for expr in exprs {
            worklist.push(DismantleItem::Expr(Box::new(expr)));
        }
    }
    for expr in select.cluster_by {
        worklist.push(DismantleItem::Expr(Box::new(expr)));
    }
    for expr in select.distribute_by {
        worklist.push(DismantleItem::Expr(Box::new(expr)));
    }
    for ord in select.sort_by {
        worklist.push(DismantleItem::OrderByExpr(Box::new(ord)));
    }
    if let Some(having) = select.having {
        worklist.push(DismantleItem::Expr(Box::new(having)));
    }
    if let Some(qualify) = select.qualify {
        worklist.push(DismantleItem::Expr(Box::new(qualify)));
    }
    for lv in select.lateral_views {
        worklist.push(DismantleItem::Expr(Box::new(lv.lateral_view)));
    }
}

/// Push nested AST children of a `SelectItem` onto `worklist`.
fn dismantle_select_item(item: SelectItem, worklist: &mut Vec<DismantleItem>) {
    match item {
        SelectItem::UnnamedExpr(expr)
        | SelectItem::ExprWithAlias { expr, .. }
        | SelectItem::ExprWithAliases { expr, .. }
        | SelectItem::QualifiedWildcard(SelectItemQualifiedWildcardKind::Expr(expr), _) => {
            worklist.push(DismantleItem::Expr(Box::new(expr)));
        }
        SelectItem::QualifiedWildcard(SelectItemQualifiedWildcardKind::ObjectName(_), _)
        | SelectItem::Wildcard(_) => {}
    }
}

/// Push nested AST children of a `TableWithJoins` onto `worklist`.
fn dismantle_twj(twj: TableWithJoins, worklist: &mut Vec<DismantleItem>) {
    worklist.push(DismantleItem::TableFactor(Box::new(twj.relation)));
    for join in twj.joins {
        worklist.push(DismantleItem::TableFactor(Box::new(join.relation)));
        dismantle_join_operator(join.join_operator, worklist);
    }
}

/// Push nested constraint expressions of a `JoinOperator` onto `worklist`.
fn dismantle_join_operator(op: JoinOperator, worklist: &mut Vec<DismantleItem>) {
    match op {
        JoinOperator::Join(constraint)
        | JoinOperator::Inner(constraint)
        | JoinOperator::Left(constraint)
        | JoinOperator::LeftOuter(constraint)
        | JoinOperator::Right(constraint)
        | JoinOperator::RightOuter(constraint)
        | JoinOperator::FullOuter(constraint)
        | JoinOperator::CrossJoin(constraint)
        | JoinOperator::Semi(constraint)
        | JoinOperator::LeftSemi(constraint)
        | JoinOperator::RightSemi(constraint)
        | JoinOperator::Anti(constraint)
        | JoinOperator::LeftAnti(constraint)
        | JoinOperator::RightAnti(constraint)
        | JoinOperator::StraightJoin(constraint) => {
            if let JoinConstraint::On(expr) = constraint {
                worklist.push(DismantleItem::Expr(Box::new(expr)));
            }
        }
        JoinOperator::AsOf {
            match_condition,
            constraint,
        } => {
            worklist.push(DismantleItem::Expr(Box::new(match_condition)));
            if let JoinConstraint::On(expr) = constraint {
                worklist.push(DismantleItem::Expr(Box::new(expr)));
            }
        }
        JoinOperator::CrossApply
        | JoinOperator::OuterApply
        | JoinOperator::ArrayJoin
        | JoinOperator::LeftArrayJoin
        | JoinOperator::InnerArrayJoin => {}
    }
}

/// Push nested AST children of a `TableFactor` onto `worklist`.
fn dismantle_table_factor(factor: TableFactor, worklist: &mut Vec<DismantleItem>) {
    match factor {
        TableFactor::Table {
            args,
            with_hints,
            json_path,
            ..
        } => {
            if let Some(fn_args) = args {
                for arg in fn_args.args {
                    worklist.push(DismantleItem::FunctionArg(Box::new(arg)));
                }
            }
            for hint in with_hints {
                worklist.push(DismantleItem::Expr(Box::new(hint)));
            }
            if let Some(path) = json_path {
                dismantle_expr::dismantle_json_path(path, worklist);
            }
        }
        TableFactor::Derived { subquery, .. } => worklist.push(DismantleItem::Query(subquery)),
        TableFactor::NestedJoin {
            table_with_joins, ..
        } => worklist.push(DismantleItem::TableWithJoins(table_with_joins)),
        TableFactor::TableFunction { expr, .. }
        | TableFactor::UnpivotExpr {
            expression: expr, ..
        }
        | TableFactor::JsonTable {
            json_expr: expr, ..
        }
        | TableFactor::OpenJsonTable {
            json_expr: expr, ..
        } => worklist.push(DismantleItem::Expr(Box::new(expr))),
        TableFactor::Function { args, .. } => {
            for arg in args {
                worklist.push(DismantleItem::FunctionArg(Box::new(arg)));
            }
        }
        TableFactor::UNNEST { array_exprs, .. } => {
            for expr in array_exprs {
                worklist.push(DismantleItem::Expr(Box::new(expr)));
            }
        }
        TableFactor::Pivot {
            table,
            aggregate_functions,
            value_column,
            value_source,
            default_on_null,
            ..
        } => {
            if let Some(def) = default_on_null {
                worklist.push(DismantleItem::Expr(Box::new(def)));
            }
            dismantle_pivot(
                table,
                aggregate_functions,
                value_column,
                value_source,
                worklist,
            );
        }
        TableFactor::Unpivot {
            table,
            value,
            columns,
            ..
        } => dismantle_unpivot(table, value, columns, worklist),
        TableFactor::MatchRecognize {
            table,
            partition_by,
            order_by,
            measures,
            symbols,
            ..
        } => dismantle_match_recognize(table, partition_by, order_by, measures, symbols, worklist),
        TableFactor::XmlTable {
            namespaces,
            row_expression,
            passing,
            ..
        } => dismantle_xml_table(namespaces, row_expression, passing, worklist),
        TableFactor::SemanticView {
            dimensions,
            metrics,
            facts,
            where_clause,
            ..
        } => {
            for expr in dimensions.into_iter().chain(metrics).chain(facts) {
                worklist.push(DismantleItem::Expr(Box::new(expr)));
            }
            if let Some(wc) = where_clause {
                worklist.push(DismantleItem::Expr(Box::new(wc)));
            }
        }
    }
}

/// Push nested AST children of `TableFactor::Unpivot` onto `worklist`.
fn dismantle_unpivot(
    table: Box<TableFactor>,
    value: Expr,
    columns: Vec<ExprWithAlias>,
    worklist: &mut Vec<DismantleItem>,
) {
    worklist.push(DismantleItem::TableFactor(table));
    worklist.push(DismantleItem::Expr(Box::new(value)));
    for col in columns {
        worklist.push(DismantleItem::Expr(Box::new(col.expr)));
    }
}

/// Push nested AST children of `TableFactor::Pivot` onto `worklist`.
fn dismantle_pivot(
    table: Box<TableFactor>,
    aggregate_functions: Vec<ExprWithAlias>,
    value_column: Vec<Expr>,
    value_source: PivotValueSource,
    worklist: &mut Vec<DismantleItem>,
) {
    worklist.push(DismantleItem::TableFactor(table));
    for item in aggregate_functions {
        worklist.push(DismantleItem::Expr(Box::new(item.expr)));
    }
    for expr in value_column {
        worklist.push(DismantleItem::Expr(Box::new(expr)));
    }
    match value_source {
        PivotValueSource::List(items) => {
            for item in items {
                worklist.push(DismantleItem::Expr(Box::new(item.expr)));
            }
        }
        PivotValueSource::Any(orders) => {
            for ord in orders {
                worklist.push(DismantleItem::OrderByExpr(Box::new(ord)));
            }
        }
        PivotValueSource::Subquery(subquery) => worklist.push(DismantleItem::Query(subquery)),
    }
}

/// Push nested AST children of `TableFactor::MatchRecognize` onto `worklist`.
fn dismantle_match_recognize(
    table: Box<TableFactor>,
    partition_by: Vec<Expr>,
    order_by: Vec<OrderByExpr>,
    measures: Vec<Measure>,
    symbols: Vec<SymbolDefinition>,
    worklist: &mut Vec<DismantleItem>,
) {
    worklist.push(DismantleItem::TableFactor(table));
    for expr in partition_by {
        worklist.push(DismantleItem::Expr(Box::new(expr)));
    }
    for ord in order_by {
        worklist.push(DismantleItem::OrderByExpr(Box::new(ord)));
    }
    for measure in measures {
        worklist.push(DismantleItem::Expr(Box::new(measure.expr)));
    }
    for sym in symbols {
        worklist.push(DismantleItem::Expr(Box::new(sym.definition)));
    }
}

/// Push nested AST children of `TableFactor::XmlTable` onto `worklist`.
fn dismantle_xml_table(
    namespaces: Vec<XmlNamespaceDefinition>,
    row_expression: Expr,
    passing: XmlPassingClause,
    worklist: &mut Vec<DismantleItem>,
) {
    for ns in namespaces {
        worklist.push(DismantleItem::Expr(Box::new(ns.uri)));
    }
    worklist.push(DismantleItem::Expr(Box::new(row_expression)));
    for arg in passing.arguments {
        worklist.push(DismantleItem::Expr(Box::new(arg.expr)));
    }
}

/// Push nested AST children of a `Function` onto `worklist`.
fn dismantle_function(func: Function, worklist: &mut Vec<DismantleItem>) {
    dismantle_function_args(func.parameters, worklist);
    dismantle_function_args(func.args, worklist);
    if let Some(filter) = func.filter {
        worklist.push(DismantleItem::Expr(filter));
    }
    for ord in func.within_group {
        worklist.push(DismantleItem::OrderByExpr(Box::new(ord)));
    }
    if let Some(WindowType::WindowSpec(spec)) = func.over {
        for part in spec.partition_by {
            worklist.push(DismantleItem::Expr(Box::new(part)));
        }
        for ord in spec.order_by {
            worklist.push(DismantleItem::OrderByExpr(Box::new(ord)));
        }
    }
}

/// Push nested AST children of a `FunctionArguments` onto `worklist`.
fn dismantle_function_args(args: FunctionArguments, worklist: &mut Vec<DismantleItem>) {
    match args {
        FunctionArguments::None => {}
        FunctionArguments::Subquery(subquery) => worklist.push(DismantleItem::Query(subquery)),
        FunctionArguments::List(list) => {
            for arg in list.args {
                worklist.push(DismantleItem::FunctionArg(Box::new(arg)));
            }
        }
    }
}

/// Push nested AST children of a `FunctionArg` onto `worklist`.
fn dismantle_function_arg(arg: FunctionArg, worklist: &mut Vec<DismantleItem>) {
    let inner = match arg {
        FunctionArg::Named { arg: inner, .. } | FunctionArg::Unnamed(inner) => inner,
        FunctionArg::ExprNamed {
            name, arg: inner, ..
        } => {
            worklist.push(DismantleItem::Expr(Box::new(name)));
            inner
        }
    };
    if let FunctionArgExpr::Expr(expr) = inner {
        worklist.push(DismantleItem::Expr(Box::new(expr)));
    }
}
