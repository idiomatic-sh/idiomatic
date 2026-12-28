//! Explicit iterative SQL AST dismantler preventing recursive `Drop` stack overflows.
//!
//! `sqlparser::ast` owns deeply nested `Box<Query>`, `Box<SetExpr>`, `Box<Select>`, `Box<Expr>`,
//! `Box<TableFactor>`, `Box<TableWithJoins>`, and `Box<Statement>` chains whose derived `Drop`
//! recurses linearly with AST depth. Dismantling owned statements via an explicit heap worklist
//! ensures destruction runs in O(1) native stack space.

use super::{dismantle_expr, dismantle_stmt, dismantle_type};
use sqlparser::ast::{
    DataType, Expr, ExprWithAlias, Function, FunctionArg, FunctionArgExpr, FunctionArgumentClause,
    FunctionArguments, GroupByExpr, HavingBound, JoinConstraint, JoinOperator, LimitClause,
    ListAggOnOverflow, Measure, NamedWindowDefinition, NamedWindowExpr, OrderByExpr, OrderByKind,
    PivotValueSource, Query, Select, SelectItem, SelectItemQualifiedWildcardKind, SetExpr,
    Statement, SymbolDefinition, TableFactor, TableWithJoins, WindowFrameBound, WindowSpec,
    WindowType, XmlNamespaceDefinition, XmlPassingClause,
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

/// Heap-backed iterative SQL AST dismantler preventing recursive `Drop` stack overflows.
pub(super) struct Dismantler(pub(super) Vec<DismantleItem>);

/// Iteratively dismantle and drop all owned `statements` using O(1) native stack space.
pub(in super::super) fn dismantle_statements(statements: Vec<Statement>) {
    let mut dismantler = Dismantler(
        statements
            .into_iter()
            .map(|stmt| DismantleItem::Statement(Box::new(stmt)))
            .collect(),
    );
    while let Some(item) = dismantler.0.pop() {
        match item {
            DismantleItem::Statement(stmt) => {
                dismantle_stmt::dismantle_statement(*stmt, &mut dismantler.0);
            }
            DismantleItem::Query(query) => dismantler.dismantle_query(*query),
            DismantleItem::SetExpr(set_expr) => dismantler.dismantle_set_expr(*set_expr),
            DismantleItem::Select(select) => dismantler.dismantle_select(*select),
            DismantleItem::TableWithJoins(twj) => dismantler.dismantle_twj(*twj),
            DismantleItem::TableFactor(factor) => dismantler.dismantle_table_factor(*factor),
            DismantleItem::Expr(expr) => dismantle_expr::dismantle_expr(*expr, &mut dismantler.0),
            DismantleItem::DataType(dt) => {
                dismantle_type::dismantle_data_type(*dt, &mut dismantler.0);
            }
            DismantleItem::Function(func) => dismantler.dismantle_function(*func),
            DismantleItem::FunctionArg(arg) => dismantler.dismantle_function_arg(*arg),
            DismantleItem::OrderByExpr(order) => {
                dismantler.0.push(DismantleItem::Expr(Box::new(order.expr)));
            }
            DismantleItem::SelectItem(sel_item) => dismantler.dismantle_select_item(*sel_item),
        }
    }
}

impl Dismantler {
    /// Push nested AST children of a `Query` onto `self.0`.
    fn dismantle_query(&mut self, query: Query) {
        if let Some(with) = query.with {
            for cte in with.cte_tables {
                self.0.push(DismantleItem::Query(cte.query));
            }
        }
        self.0.push(DismantleItem::SetExpr(query.body));
        if let Some(order_by) = query.order_by
            && let OrderByKind::Expressions(exprs) = order_by.kind
        {
            for ord in exprs {
                self.0.push(DismantleItem::OrderByExpr(Box::new(ord)));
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
                        self.0.push(DismantleItem::Expr(Box::new(lim)));
                    }
                    if let Some(off) = offset {
                        self.0.push(DismantleItem::Expr(Box::new(off.value)));
                    }
                    for expr in limit_by {
                        self.0.push(DismantleItem::Expr(Box::new(expr)));
                    }
                }
                LimitClause::OffsetCommaLimit { offset, limit } => {
                    self.0.push(DismantleItem::Expr(Box::new(offset)));
                    self.0.push(DismantleItem::Expr(Box::new(limit)));
                }
            }
        }
        if let Some(fetch) = query.fetch
            && let Some(qty) = fetch.quantity
        {
            self.0.push(DismantleItem::Expr(Box::new(qty)));
        }
    }

    /// Push nested AST children of a `SetExpr` onto `self.0`.
    fn dismantle_set_expr(&mut self, set_expr: SetExpr) {
        match set_expr {
            SetExpr::Select(select) => self.0.push(DismantleItem::Select(select)),
            SetExpr::Query(query) => self.0.push(DismantleItem::Query(query)),
            SetExpr::SetOperation { left, right, .. } => {
                self.0.push(DismantleItem::SetExpr(left));
                self.0.push(DismantleItem::SetExpr(right));
            }
            SetExpr::Values(values) => {
                for expr in values.rows.into_iter().flat_map(|row| row.content) {
                    self.0.push(DismantleItem::Expr(Box::new(expr)));
                }
            }
            SetExpr::Insert(stmt)
            | SetExpr::Update(stmt)
            | SetExpr::Delete(stmt)
            | SetExpr::Merge(stmt) => self.0.push(DismantleItem::Statement(Box::new(stmt))),
            SetExpr::Table(_) => {}
        }
    }

    /// Push nested AST children of a `Select` onto `self.0`.
    fn dismantle_select(&mut self, select: Select) {
        for item in select.projection {
            self.0.push(DismantleItem::SelectItem(Box::new(item)));
        }
        for twj in select.from {
            self.0.push(DismantleItem::TableWithJoins(Box::new(twj)));
        }
        if let Some(pre) = select.prewhere {
            self.0.push(DismantleItem::Expr(Box::new(pre)));
        }
        if let Some(sel) = select.selection {
            self.0.push(DismantleItem::Expr(Box::new(sel)));
        }
        if let GroupByExpr::Expressions(exprs, _) = select.group_by {
            for expr in exprs {
                self.0.push(DismantleItem::Expr(Box::new(expr)));
            }
        }
        for expr in select.cluster_by {
            self.0.push(DismantleItem::Expr(Box::new(expr)));
        }
        for expr in select.distribute_by {
            self.0.push(DismantleItem::Expr(Box::new(expr)));
        }
        for ord in select.sort_by {
            self.0.push(DismantleItem::OrderByExpr(Box::new(ord)));
        }
        if let Some(having) = select.having {
            self.0.push(DismantleItem::Expr(Box::new(having)));
        }
        for NamedWindowDefinition(_, win_expr) in select.named_window {
            if let NamedWindowExpr::WindowSpec(spec) = win_expr {
                self.dismantle_window_spec(spec);
            }
        }
        if let Some(qualify) = select.qualify {
            self.0.push(DismantleItem::Expr(Box::new(qualify)));
        }
        for lv in select.lateral_views {
            self.0.push(DismantleItem::Expr(Box::new(lv.lateral_view)));
        }
    }

    /// Push nested AST children of a `SelectItem` onto `self.0`.
    fn dismantle_select_item(&mut self, item: SelectItem) {
        match item {
            SelectItem::UnnamedExpr(expr)
            | SelectItem::ExprWithAlias { expr, .. }
            | SelectItem::ExprWithAliases { expr, .. }
            | SelectItem::QualifiedWildcard(SelectItemQualifiedWildcardKind::Expr(expr), _) => {
                self.0.push(DismantleItem::Expr(Box::new(expr)));
            }
            SelectItem::QualifiedWildcard(SelectItemQualifiedWildcardKind::ObjectName(_), _)
            | SelectItem::Wildcard(_) => {}
        }
    }

    /// Push nested AST children of a `TableWithJoins` onto `self.0`.
    fn dismantle_twj(&mut self, twj: TableWithJoins) {
        self.0
            .push(DismantleItem::TableFactor(Box::new(twj.relation)));
        for join in twj.joins {
            self.0
                .push(DismantleItem::TableFactor(Box::new(join.relation)));
            self.dismantle_join_operator(join.join_operator);
        }
    }

    /// Push nested constraint expressions of a `JoinOperator` onto `self.0`.
    fn dismantle_join_operator(&mut self, op: JoinOperator) {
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
                    self.0.push(DismantleItem::Expr(Box::new(expr)));
                }
            }
            JoinOperator::AsOf {
                match_condition,
                constraint,
            } => {
                self.0.push(DismantleItem::Expr(Box::new(match_condition)));
                if let JoinConstraint::On(expr) = constraint {
                    self.0.push(DismantleItem::Expr(Box::new(expr)));
                }
            }
            JoinOperator::CrossApply
            | JoinOperator::OuterApply
            | JoinOperator::ArrayJoin
            | JoinOperator::LeftArrayJoin
            | JoinOperator::InnerArrayJoin => {}
        }
    }

    /// Push nested AST children of a `TableFactor` onto `self.0`.
    fn dismantle_table_factor(&mut self, factor: TableFactor) {
        let to_expr = |ex| DismantleItem::Expr(Box::new(ex));
        let to_arg = |arg| DismantleItem::FunctionArg(Box::new(arg));
        match factor {
            TableFactor::Table {
                args,
                with_hints,
                json_path,
                ..
            } => {
                self.0
                    .extend(args.into_iter().flat_map(|fa| fa.args).map(to_arg));
                self.0.extend(with_hints.into_iter().map(to_expr));
                if let Some(path) = json_path {
                    dismantle_expr::dismantle_json_path(path, &mut self.0);
                }
            }
            TableFactor::Derived { subquery, .. } => self.0.push(DismantleItem::Query(subquery)),
            TableFactor::NestedJoin {
                table_with_joins, ..
            } => self.0.push(DismantleItem::TableWithJoins(table_with_joins)),
            TableFactor::TableFunction { expr, .. }
            | TableFactor::UnpivotExpr {
                expression: expr, ..
            } => self.0.push(to_expr(expr)),
            TableFactor::JsonTable {
                json_expr, columns, ..
            } => {
                self.0.push(to_expr(json_expr));
                dismantle_type::dismantle_json_table_columns(columns, &mut self.0);
            }
            TableFactor::OpenJsonTable {
                json_expr, columns, ..
            } => {
                self.0.push(to_expr(json_expr));
                self.0.extend(
                    columns
                        .into_iter()
                        .map(|col| DismantleItem::DataType(Box::new(col.r#type))),
                );
            }
            TableFactor::Function { args, .. } => self.0.extend(args.into_iter().map(to_arg)),
            TableFactor::UNNEST { array_exprs, .. } => {
                self.0.extend(array_exprs.into_iter().map(to_expr));
            }
            TableFactor::Pivot {
                table,
                aggregate_functions,
                value_column,
                value_source,
                default_on_null,
                ..
            } => {
                self.0.extend(default_on_null.map(to_expr));
                self.dismantle_pivot(table, aggregate_functions, value_column, value_source);
            }
            TableFactor::Unpivot {
                table,
                value,
                columns,
                ..
            } => self.dismantle_unpivot(table, value, columns),
            TableFactor::MatchRecognize {
                table,
                partition_by,
                order_by,
                measures,
                symbols,
                ..
            } => self.dismantle_match_recognize(table, partition_by, order_by, measures, symbols),
            TableFactor::XmlTable {
                namespaces,
                row_expression,
                passing,
                columns,
                ..
            } => {
                self.dismantle_xml_table(namespaces, row_expression, passing);
                for col in columns {
                    dismantle_type::dismantle_xml_table_column(col, &mut self.0);
                }
            }
            TableFactor::SemanticView {
                dimensions,
                metrics,
                facts,
                where_clause,
                ..
            } => self.0.extend(
                dimensions
                    .into_iter()
                    .chain(metrics)
                    .chain(facts)
                    .chain(where_clause)
                    .map(to_expr),
            ),
        }
    }

    /// Push nested AST children of `TableFactor::Unpivot` onto `self.0`.
    fn dismantle_unpivot(
        &mut self,
        table: Box<TableFactor>,
        value: Expr,
        columns: Vec<ExprWithAlias>,
    ) {
        self.0.push(DismantleItem::TableFactor(table));
        self.0.push(DismantleItem::Expr(Box::new(value)));
        for col in columns {
            self.0.push(DismantleItem::Expr(Box::new(col.expr)));
        }
    }

    /// Push nested AST children of `TableFactor::Pivot` onto `self.0`.
    fn dismantle_pivot(
        &mut self,
        table: Box<TableFactor>,
        aggregate_functions: Vec<ExprWithAlias>,
        value_column: Vec<Expr>,
        value_source: PivotValueSource,
    ) {
        self.0.push(DismantleItem::TableFactor(table));
        for item in aggregate_functions {
            self.0.push(DismantleItem::Expr(Box::new(item.expr)));
        }
        for expr in value_column {
            self.0.push(DismantleItem::Expr(Box::new(expr)));
        }
        match value_source {
            PivotValueSource::List(items) => {
                for item in items {
                    self.0.push(DismantleItem::Expr(Box::new(item.expr)));
                }
            }
            PivotValueSource::Any(orders) => {
                for ord in orders {
                    self.0.push(DismantleItem::OrderByExpr(Box::new(ord)));
                }
            }
            PivotValueSource::Subquery(subquery) => self.0.push(DismantleItem::Query(subquery)),
        }
    }

    /// Push nested AST children of `TableFactor::MatchRecognize` onto `self.0`.
    fn dismantle_match_recognize(
        &mut self,
        table: Box<TableFactor>,
        partition_by: Vec<Expr>,
        order_by: Vec<OrderByExpr>,
        measures: Vec<Measure>,
        symbols: Vec<SymbolDefinition>,
    ) {
        self.0.push(DismantleItem::TableFactor(table));
        for expr in partition_by {
            self.0.push(DismantleItem::Expr(Box::new(expr)));
        }
        for ord in order_by {
            self.0.push(DismantleItem::OrderByExpr(Box::new(ord)));
        }
        for measure in measures {
            self.0.push(DismantleItem::Expr(Box::new(measure.expr)));
        }
        for sym in symbols {
            self.0.push(DismantleItem::Expr(Box::new(sym.definition)));
        }
    }

    /// Push nested AST children of `TableFactor::XmlTable` onto `self.0`.
    fn dismantle_xml_table(
        &mut self,
        namespaces: Vec<XmlNamespaceDefinition>,
        row_expression: Expr,
        passing: XmlPassingClause,
    ) {
        for ns in namespaces {
            self.0.push(DismantleItem::Expr(Box::new(ns.uri)));
        }
        self.0.push(DismantleItem::Expr(Box::new(row_expression)));
        for arg in passing.arguments {
            self.0.push(DismantleItem::Expr(Box::new(arg.expr)));
        }
    }

    /// Push nested expressions of a `WindowFrameBound` onto `self.0`.
    fn dismantle_window_frame_bound(&mut self, bound: WindowFrameBound) {
        match bound {
            WindowFrameBound::Preceding(Some(expr)) | WindowFrameBound::Following(Some(expr)) => {
                self.0.push(DismantleItem::Expr(expr));
            }
            WindowFrameBound::CurrentRow
            | WindowFrameBound::Preceding(None)
            | WindowFrameBound::Following(None) => {}
        }
    }

    /// Push nested AST children of a `WindowSpec` (partition, order, and frame bounds) onto `self.0`.
    fn dismantle_window_spec(&mut self, spec: WindowSpec) {
        for part in spec.partition_by {
            self.0.push(DismantleItem::Expr(Box::new(part)));
        }
        for ord in spec.order_by {
            self.0.push(DismantleItem::OrderByExpr(Box::new(ord)));
        }
        if let Some(frame) = spec.window_frame {
            self.dismantle_window_frame_bound(frame.start_bound);
            if let Some(end_bound) = frame.end_bound {
                self.dismantle_window_frame_bound(end_bound);
            }
        }
    }

    /// Push nested AST children of a `Function` onto `self.0`.
    fn dismantle_function(&mut self, func: Function) {
        self.dismantle_function_args(func.parameters);
        self.dismantle_function_args(func.args);
        if let Some(filter) = func.filter {
            self.0.push(DismantleItem::Expr(filter));
        }
        for ord in func.within_group {
            self.0.push(DismantleItem::OrderByExpr(Box::new(ord)));
        }
        if let Some(WindowType::WindowSpec(spec)) = func.over {
            self.dismantle_window_spec(spec);
        }
    }

    /// Push nested AST children of a `FunctionArguments` onto `self.0`.
    fn dismantle_function_args(&mut self, args: FunctionArguments) {
        match args {
            FunctionArguments::None => {}
            FunctionArguments::Subquery(subquery) => self.0.push(DismantleItem::Query(subquery)),
            FunctionArguments::List(list) => {
                for arg in list.args {
                    self.0.push(DismantleItem::FunctionArg(Box::new(arg)));
                }
                for clause in list.clauses {
                    match clause {
                        FunctionArgumentClause::Where(expr)
                        | FunctionArgumentClause::Limit(expr)
                        | FunctionArgumentClause::Having(HavingBound(_, expr)) => {
                            self.0.push(DismantleItem::Expr(Box::new(expr)));
                        }
                        FunctionArgumentClause::OrderBy(exprs) => {
                            self.0.extend(
                                exprs
                                    .into_iter()
                                    .map(|ord| DismantleItem::OrderByExpr(Box::new(ord))),
                            );
                        }
                        FunctionArgumentClause::OnOverflow(ListAggOnOverflow::Truncate {
                            filler: Some(expr),
                            ..
                        }) => self.0.push(DismantleItem::Expr(expr)),
                        FunctionArgumentClause::JsonReturningClause(ret) => {
                            self.0
                                .push(DismantleItem::DataType(Box::new(ret.data_type)));
                        }
                        FunctionArgumentClause::OnOverflow(
                            ListAggOnOverflow::Error
                            | ListAggOnOverflow::Truncate { filler: None, .. },
                        )
                        | FunctionArgumentClause::IgnoreOrRespectNulls(_)
                        | FunctionArgumentClause::Separator(_)
                        | FunctionArgumentClause::JsonNullClause(_) => {}
                    }
                }
            }
        }
    }

    /// Push nested AST children of a `FunctionArg` onto `self.0`.
    fn dismantle_function_arg(&mut self, arg: FunctionArg) {
        let inner = match arg {
            FunctionArg::Named { arg: inner, .. } | FunctionArg::Unnamed(inner) => inner,
            FunctionArg::ExprNamed {
                name, arg: inner, ..
            } => {
                self.0.push(DismantleItem::Expr(Box::new(name)));
                inner
            }
        };
        if let FunctionArgExpr::Expr(expr) = inner {
            self.0.push(DismantleItem::Expr(Box::new(expr)));
        }
    }
}
