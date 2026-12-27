//! Iterative `TableFactor` dispatch across all `sqlparser::ast::TableFactor` variants.

use super::super::types::{DecodedRange, LowerError, ObjectNames, SqlNode};
use super::builder::LowerCtx;
use super::lower_driver::{LowerDriver, LowerStep};
use super::lower_expr::{ExprStep, OptionalExpr};
use super::lower_from::{FromStep, OptionalTableAlias, attach_optional_alias};
use super::lower_query::QueryStep;
use super::lower_query_clauses::ClauseStep;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use ryo_language::ByteSpan;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use sqlparser::ast::{
    Expr, ExprWithAlias, FunctionArg, Ident, Measure, ObjectName, OrderByExpr, PivotValueSource,
    Query, SymbolDefinition, TableFactor as Tf, TableWithJoins, XmlNamespaceDefinition,
    XmlPassingClause,
};

/// Empty object names sentinel for anonymous table-factor productions.
const NO_NAMES: ObjectNames = ObjectNames {
    simple: DecodedRange::Absent,
    qualified: DecodedRange::Absent,
};

/// Closed optional slice of table-valued function arguments.
#[derive(Clone, Copy)]
enum OptionalFnArgs<'a> {
    /// Table reference carries no argument list.
    Absent,
    /// Table reference carries function arguments.
    Present(&'a [FunctionArg]),
}

/// Borrowed lowering context for `TableFactor` variants.
struct FactorLower<'a, 'ctx, 'src> {
    /// Mutable lowering cursor.
    ctx: &'ctx mut LowerCtx<'src>,
    /// Shared iterative lowering driver.
    driver: &'ctx mut LowerDriver<'a>,
    /// Target structural role for the lowered factor node.
    role: Role,
}

impl<'a> FactorLower<'a, '_, '_> {
    /// Return a zero-length byte span anchored at `bom`.
    const fn empty_span(&self) -> ByteSpan {
        ByteSpan {
            start: self.ctx.bom,
            end: self.ctx.bom,
        }
    }

    /// Allocate a `Node::TableRef` container with optional alias and schedule `EmitNode(node)`.
    fn alloc_ref(
        &mut self,
        init_span: ByteSpan,
        names: ObjectNames,
        alias: OptionalTableAlias<'_>,
    ) -> SqlNode {
        let node = self.ctx.alloc_node(
            Node::TableRef,
            self.role,
            init_span,
            NodeOperator::Absent,
            names.simple,
            names.qualified,
        );
        attach_optional_alias(self.ctx, node, alias);
        self.driver.push_step(LowerStep::EmitNode(node));
        node
    }

    /// Schedule one child expression attached to `parent` with bottom-up span unioning.
    fn push_expr(&mut self, parent: SqlNode, expr: &'a Expr, role: Role) {
        self.driver.push_step(LowerStep::AttachAndUnion { parent });
        self.driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, role)));
    }

    /// Schedule a nested `TableFactor` attached to `parent` with bottom-up span unioning.
    fn push_factor(&mut self, parent: SqlNode, table: &'a Tf) {
        self.driver.push_step(LowerStep::AttachAndUnion { parent });
        self.driver.push_step(LowerStep::From(FromStep::EnterFactor(
            table,
            Role::Relation,
        )));
    }

    /// Schedule a slice of `FunctionArg` items attached to `parent`.
    fn push_fn_args(&mut self, parent: SqlNode, args: &'a [FunctionArg]) {
        for arg in args.iter().rev() {
            self.driver
                .push_step(LowerStep::Expr(ExprStep::EnterFunctionArg {
                    func_node: parent,
                    arg,
                }));
        }
    }

    /// Lower `TableFactor::Table` with optional arguments and hints.
    fn enter_table(
        &mut self,
        name: &ObjectName,
        alias: OptionalTableAlias<'_>,
        args: OptionalFnArgs<'a>,
        with_hints: &'a [Expr],
    ) {
        let span = self.ctx.object_name_span(name);
        let names = self.ctx.intern_object_name(name);
        let node = self.alloc_ref(span, names, alias);
        for hint in with_hints.iter().rev() {
            self.push_expr(node, hint, Role::None);
        }
        if let OptionalFnArgs::Present(fn_args) = args {
            self.push_fn_args(node, fn_args);
        }
    }

    /// Lower `TableFactor::Derived`.
    fn enter_derived(&mut self, subquery: &'a Query, alias: OptionalTableAlias<'a>) {
        self.driver
            .push_step(LowerStep::From(FromStep::FinishDerived {
                role: self.role,
                alias,
            }));
        self.driver
            .push_step(LowerStep::Query(QueryStep::EnterQuery(
                subquery,
                Role::Body,
            )));
    }

    /// Lower `TableFactor::NestedJoin`.
    fn enter_nested_join(&mut self, twj: &'a TableWithJoins, alias: OptionalTableAlias<'a>) {
        self.driver
            .push_step(LowerStep::From(FromStep::FinishNestedJoin {
                role: self.role,
                alias,
            }));
        self.driver
            .push_step(LowerStep::From(FromStep::EnterTwj(twj)));
    }

    /// Lower a single-expression `TableFactor` (`TableFunction`, `JsonTable`, `OpenJsonTable`, `UnpivotExpr`).
    fn enter_single_expr(
        &mut self,
        init_span: ByteSpan,
        expr: &'a Expr,
        alias: OptionalTableAlias<'_>,
    ) {
        let node = self.alloc_ref(init_span, NO_NAMES, alias);
        self.push_expr(node, expr, Role::None);
    }

    /// Lower `TableFactor::Function` (`FROM fn(args)`).
    fn enter_function(
        &mut self,
        name: &ObjectName,
        args: &'a [FunctionArg],
        alias: OptionalTableAlias<'_>,
    ) {
        let span = self.ctx.object_name_span(name);
        let names = self.ctx.intern_object_name(name);
        let node = self.alloc_ref(span, names, alias);
        self.push_fn_args(node, args);
    }

    /// Lower `TableFactor::UNNEST`.
    fn enter_unnest(&mut self, array_exprs: &'a [Expr], alias: OptionalTableAlias<'_>) {
        let node = self.alloc_ref(self.empty_span(), NO_NAMES, alias);
        for expr in array_exprs.iter().rev() {
            self.push_expr(node, expr, Role::None);
        }
    }

    /// Lower `TableFactor::Pivot`.
    fn enter_pivot(
        &mut self,
        table: &'a Tf,
        aggregate_functions: &'a [ExprWithAlias],
        value_column: &'a [Expr],
        value_source: &'a PivotValueSource,
        default_on_null: OptionalExpr<'a>,
        alias: OptionalTableAlias<'_>,
    ) {
        let node = self.alloc_ref(self.empty_span(), NO_NAMES, alias);
        if let OptionalExpr::Present(def) = default_on_null {
            self.push_expr(node, def, Role::None);
        }
        match value_source {
            PivotValueSource::List(items) => {
                for item in items.iter().rev() {
                    self.push_expr(node, &item.expr, Role::None);
                }
            }
            PivotValueSource::Any(orders) => {
                if !orders.is_empty() {
                    self.driver
                        .push_step(LowerStep::AttachAndUnion { parent: node });
                    self.driver
                        .push_step(LowerStep::Clause(ClauseStep::EnterOrderByList(orders)));
                }
            }
            PivotValueSource::Subquery(subquery) => {
                self.driver
                    .push_step(LowerStep::AttachAndUnion { parent: node });
                self.driver
                    .push_step(LowerStep::Query(QueryStep::EnterQuery(
                        subquery,
                        Role::Body,
                    )));
            }
        }
        for expr in value_column.iter().rev() {
            self.push_expr(node, expr, Role::None);
        }
        for item in aggregate_functions.iter().rev() {
            self.push_expr(node, &item.expr, Role::None);
        }
        self.push_factor(node, table);
    }

    /// Lower `TableFactor::Unpivot`.
    fn enter_unpivot(
        &mut self,
        table: &'a Tf,
        value: &'a Expr,
        name: &Ident,
        columns: &'a [ExprWithAlias],
        alias: OptionalTableAlias<'_>,
    ) {
        let span = self.ctx.raw_span(name.span);
        let node = self.alloc_ref(span, NO_NAMES, alias);
        for col in columns.iter().rev() {
            self.push_expr(node, &col.expr, Role::None);
        }
        self.push_expr(node, value, Role::None);
        self.push_factor(node, table);
    }

    /// Lower `TableFactor::MatchRecognize`.
    fn enter_match_recognize(
        &mut self,
        table: &'a Tf,
        partition_by: &'a [Expr],
        order_by: &'a [OrderByExpr],
        measures: &'a [Measure],
        symbols: &'a [SymbolDefinition],
        alias: OptionalTableAlias<'_>,
    ) {
        let node = self.alloc_ref(self.empty_span(), NO_NAMES, alias);
        for sym in symbols.iter().rev() {
            self.push_expr(node, &sym.definition, Role::None);
        }
        for measure in measures.iter().rev() {
            self.push_expr(node, &measure.expr, Role::None);
        }
        if !order_by.is_empty() {
            self.driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.driver
                .push_step(LowerStep::Clause(ClauseStep::EnterOrderByList(order_by)));
        }
        for expr in partition_by.iter().rev() {
            self.push_expr(node, expr, Role::None);
        }
        self.push_factor(node, table);
    }

    /// Lower `TableFactor::XmlTable`.
    fn enter_xml_table(
        &mut self,
        namespaces: &'a [XmlNamespaceDefinition],
        row_expression: &'a Expr,
        passing: &'a XmlPassingClause,
        alias: OptionalTableAlias<'_>,
    ) {
        let node = self.alloc_ref(self.empty_span(), NO_NAMES, alias);
        for arg in passing.arguments.iter().rev() {
            self.push_expr(node, &arg.expr, Role::None);
        }
        self.push_expr(node, row_expression, Role::None);
        for ns in namespaces.iter().rev() {
            self.push_expr(node, &ns.uri, Role::None);
        }
    }

    /// Lower `TableFactor::SemanticView`.
    fn enter_semantic_view(
        &mut self,
        name: &ObjectName,
        dimensions: &'a [Expr],
        metrics: &'a [Expr],
        facts: &'a [Expr],
        where_clause: OptionalExpr<'a>,
        alias: OptionalTableAlias<'_>,
    ) {
        let span = self.ctx.object_name_span(name);
        let names = self.ctx.intern_object_name(name);
        let node = self.alloc_ref(span, names, alias);
        if let OptionalExpr::Present(wc) = where_clause {
            self.push_expr(node, wc, Role::Condition);
        }
        for expr in facts
            .iter()
            .rev()
            .chain(metrics.iter().rev())
            .chain(dimensions.iter().rev())
        {
            self.push_expr(node, expr, Role::None);
        }
    }

    /// Schedule multi-clause `TableFactor` variants routed from `enter_table_factor`.
    fn enter_complex_factor(&mut self, factor: &'a Tf) -> Result<(), LowerError> {
        if let Tf::Pivot {
            table,
            aggregate_functions,
            value_column,
            value_source,
            default_on_null,
            alias,
        } = factor
        {
            let def = default_on_null
                .as_ref()
                .map_or(OptionalExpr::Absent, OptionalExpr::Present);
            let opt_al = alias
                .as_ref()
                .map_or(OptionalTableAlias::Absent, OptionalTableAlias::Present);
            self.enter_pivot(
                table,
                aggregate_functions,
                value_column,
                value_source,
                def,
                opt_al,
            );
        } else if let Tf::MatchRecognize {
            table,
            partition_by,
            order_by,
            measures,
            symbols,
            alias,
            ..
        } = factor
        {
            let opt_al = alias
                .as_ref()
                .map_or(OptionalTableAlias::Absent, OptionalTableAlias::Present);
            self.enter_match_recognize(table, partition_by, order_by, measures, symbols, opt_al);
        } else if let Tf::XmlTable {
            namespaces,
            row_expression,
            passing,
            alias,
            ..
        } = factor
        {
            let opt_al = alias
                .as_ref()
                .map_or(OptionalTableAlias::Absent, OptionalTableAlias::Present);
            self.enter_xml_table(namespaces, row_expression, passing, opt_al);
        } else if let Tf::SemanticView {
            name,
            dimensions,
            metrics,
            facts,
            where_clause,
            alias,
        } = factor
        {
            let wc = where_clause
                .as_ref()
                .map_or(OptionalExpr::Absent, OptionalExpr::Present);
            let opt_al = alias
                .as_ref()
                .map_or(OptionalTableAlias::Absent, OptionalTableAlias::Present);
            self.enter_semantic_view(name, dimensions, metrics, facts, wc, opt_al);
        } else {
            return Err(LowerError::UnexpectedVariant);
        }
        Ok(())
    }
}

/// Exhaustively lower one `TableFactor` without calling recursive `Spanned::span()`.
///
/// # Errors
/// Returns [`LowerError::UnexpectedVariant`] if internal variant routing is violated.
pub(super) fn enter_table_factor<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    factor: &'a Tf,
    role: Role,
) -> Result<(), LowerError> {
    let mut lo = FactorLower { ctx, driver, role };
    let empty = lo.empty_span();
    let to_alias = |opt| match opt {
        Some(tbl_alias) => OptionalTableAlias::Present(tbl_alias),
        None => OptionalTableAlias::Absent,
    };
    match factor {
        Tf::Table {
            name,
            alias,
            args,
            with_hints,
            ..
        } => {
            let fn_args = args.as_ref().map_or(OptionalFnArgs::Absent, |fa| {
                OptionalFnArgs::Present(fa.args.as_slice())
            });
            lo.enter_table(name, to_alias(alias.as_ref()), fn_args, with_hints);
        }
        Tf::Derived {
            subquery, alias, ..
        } => lo.enter_derived(subquery, to_alias(alias.as_ref())),
        Tf::NestedJoin {
            table_with_joins,
            alias,
        } => lo.enter_nested_join(table_with_joins, to_alias(alias.as_ref())),
        Tf::TableFunction { expr, alias } => {
            lo.enter_single_expr(empty, expr, to_alias(alias.as_ref()));
        }
        Tf::Function {
            name, args, alias, ..
        } => lo.enter_function(name, args, to_alias(alias.as_ref())),
        Tf::UNNEST {
            alias, array_exprs, ..
        } => lo.enter_unnest(array_exprs, to_alias(alias.as_ref())),
        Tf::JsonTable {
            json_expr,
            json_path,
            alias,
            ..
        } => {
            let span = lo.ctx.raw_span(json_path.span);
            lo.enter_single_expr(span, json_expr, to_alias(alias.as_ref()));
        }
        Tf::OpenJsonTable {
            json_expr,
            json_path,
            alias,
            ..
        } => {
            let span = json_path
                .as_ref()
                .map_or(empty, |path| lo.ctx.raw_span(path.span));
            lo.enter_single_expr(span, json_expr, to_alias(alias.as_ref()));
        }
        Tf::Unpivot {
            table,
            value,
            name,
            columns,
            alias,
            ..
        } => lo.enter_unpivot(table, value, name, columns, to_alias(alias.as_ref())),
        Tf::UnpivotExpr {
            expression,
            value_alias,
            attribute_alias,
        } => {
            let mut span = lo.ctx.raw_span(value_alias.span);
            if let Some(attr) = attribute_alias.as_ref() {
                span = LowerCtx::union_spans(span, lo.ctx.raw_span(attr.span));
            }
            lo.enter_single_expr(span, expression, OptionalTableAlias::Absent);
        }
        Tf::Pivot { .. }
        | Tf::MatchRecognize { .. }
        | Tf::XmlTable { .. }
        | Tf::SemanticView { .. } => lo.enter_complex_factor(factor)?,
    }
    Ok(())
}
