//! Top-level SQL script and DML/DDL statement lowering over `sqlparser`.

use super::super::constants::{KW_ALTER, KW_CREATE};
use super::super::schemas;
use super::super::types::{
    DecodedRange, LowerError, ObjectNames, SpanLookup, SqlLabel, SqlSource, SqlStorage,
    TokenLookback,
};
use super::builder::LowerCtx;
use super::lower_driver::{LowerDriver, LowerStep, Lowerer};
use super::lower_expr::ExprStep;
use super::lower_expr_other::ExprOtherLower;
use super::lower_from::FromStep;
use super::lower_query::QueryStep;
use super::lower_query_clauses::ClauseStep;
use super::lower_stmt;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, NodeOperator};
use ryo_language::{ByteSpan, Offset};
use sqlparser::ast::{
    AlterTable, CreateTable, CreateView, Delete, FromTable, Insert, OnConflictAction, OnInsert,
    Statement, TableObject, Update, UpdateTableFromKind,
};

/// Lower a parsed list of `sqlparser::ast::Statement` values into `storage.nodes` iteratively.
///
/// # Errors
/// Returns [`LowerError`] if the iterative lowering value stack violates an internal invariant.
pub(in super::super) fn lower_script(
    statements: &[Statement],
    source: SqlSource<'_>,
    bom: Offset,
    storage: &mut SqlStorage,
) -> Result<KindMask, LowerError> {
    let mut ctx = LowerCtx {
        source,
        bom,
        storage,
        present_nodes: KindMask::EMPTY,
        stmt_cursor: bom,
    };
    let script_span = ByteSpan {
        start: Offset::from(0_u32),
        end: schemas::to_offset(source.0.len(), bom),
    };
    let root = ctx.alloc_node(
        Node::Script,
        Role::None,
        script_span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    let mut driver = LowerDriver::new();
    for stmt in statements.iter().rev() {
        driver.push_step(LowerStep::AttachOnly { parent: root });
        driver.push_step(LowerStep::EnterStatement(stmt));
    }
    driver.run(&mut ctx)?;
    if !driver.results.is_empty() {
        return Err(LowerError::StackBalanceMismatch);
    }
    Ok(ctx.present_nodes)
}

/// Schedule lowering of one top-level or nested `Statement` onto `lo.driver`.
pub(super) fn enter_statement<'a>(lo: &mut Lowerer<'a, '_, '_>, stmt: &'a Statement) {
    if let Statement::Query(query) = stmt {
        lo.driver
            .push_step(LowerStep::Query(QueryStep::EnterQuery(query, Role::None)));
    } else if let Statement::Insert(insert) = stmt {
        StmtEntryLower(lo).enter_insert(insert);
    } else if let Statement::Update(update) = stmt {
        StmtEntryLower(lo).enter_update(update);
    } else if let Statement::Delete(delete) = stmt {
        StmtEntryLower(lo).enter_delete(delete);
    } else if let Statement::CreateTable(table) = stmt {
        StmtEntryLower(lo).enter_create_table(table);
    } else if let Statement::CreateView(view) = stmt {
        StmtEntryLower(lo).enter_create_view(view);
    } else if let Statement::AlterTable(alter) = stmt {
        StmtEntryLower(lo).enter_alter_table(alter);
    } else {
        lower_stmt::enter_other_statement(lo, stmt);
    }
}

/// Module-local statement lowering cursor wrapping `Lowerer`.
struct StmtEntryLower<'b, 'a, 'ctx, 'src>(&'b mut Lowerer<'a, 'ctx, 'src>);

impl<'a> StmtEntryLower<'_, 'a, '_, '_> {
    /// Schedule lowering of an `INSERT` statement's `ON DUPLICATE KEY` / `ON CONFLICT` clause.
    fn enter_insert_on(&mut self, node: super::super::types::SqlNode, on: &'a OnInsert) {
        if let OnInsert::DuplicateKeyUpdate(assigns) = on {
            for assign in assigns.iter().rev() {
                self.0
                    .driver
                    .push_step(LowerStep::AttachAndUnion { parent: node });
                self.0.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
                    &assign.value,
                    Role::None,
                )));
            }
        } else if let OnInsert::OnConflict(conflict) = on
            && let OnConflictAction::DoUpdate(do_upd) = &conflict.action
        {
            if let Some(sel) = do_upd.selection.as_ref() {
                self.0
                    .driver
                    .push_step(LowerStep::AttachAndUnion { parent: node });
                self.0
                    .driver
                    .push_step(LowerStep::Expr(ExprStep::EnterExpr(sel, Role::Condition)));
            }
            for assign in do_upd.assignments.iter().rev() {
                self.0
                    .driver
                    .push_step(LowerStep::AttachAndUnion { parent: node });
                self.0.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
                    &assign.value,
                    Role::None,
                )));
            }
        } else {
            // `OnInsert` is `#[non_exhaustive]` in `sqlparser`; all 0.64 variants are handled above.
        }
    }

    /// Schedule lowering of an `INSERT` statement onto `self.0.driver`.
    fn enter_insert(&mut self, insert: &'a Insert) {
        let mut span = self.0.ctx.raw_span(insert.insert_token.0.span);
        match &insert.table {
            TableObject::TableName(name) => {
                span = LowerCtx::union_spans(span, self.0.ctx.object_name_span(name));
            }
            TableObject::TableFunction(func) => {
                span = LowerCtx::union_spans(span, self.0.ctx.object_name_span(&func.name));
            }
            TableObject::TableQuery(_) => {}
        }
        for col in &insert.columns {
            span = LowerCtx::union_spans(span, self.0.ctx.object_name_span(col));
        }
        let node = self.0.ctx.alloc_node(
            Node::InsertStmt,
            Role::None,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        self.0.driver.push_step(LowerStep::EmitNode(node));
        for item in insert.returning.iter().flatten().rev() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Query(QueryStep::EnterSelectItem(item)));
        }
        if let Some(on) = insert.on.as_ref() {
            self.enter_insert_on(node, on);
        }
        for assign in insert.assignments.iter().rev() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
                &assign.value,
                Role::None,
            )));
        }
        if let Some(source_query) = insert.source.as_ref() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Query(QueryStep::EnterQuery(
                    source_query,
                    Role::Body,
                )));
        }
        for expr in insert.partitioned.iter().flatten().rev() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::None)));
        }
        match &insert.table {
            TableObject::TableName(_) => {}
            TableObject::TableFunction(func) => {
                self.0
                    .driver
                    .push_step(LowerStep::AttachAndUnion { parent: node });
                ExprOtherLower(self.0).enter_function(func, Role::Relation);
            }
            TableObject::TableQuery(target_query) => {
                self.0
                    .driver
                    .push_step(LowerStep::AttachAndUnion { parent: node });
                self.0
                    .driver
                    .push_step(LowerStep::Query(QueryStep::EnterQuery(
                        target_query,
                        Role::Relation,
                    )));
            }
        }
    }

    /// Schedule lowering of an `UPDATE` statement onto `self.0.driver`.
    fn enter_update(&mut self, update: &'a Update) {
        let span = self.0.ctx.raw_span(update.update_token.0.span);
        let node = self.0.ctx.alloc_node(
            Node::UpdateStmt,
            Role::None,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        self.0.driver.push_step(LowerStep::EmitNode(node));
        if let Some(items) = update.returning.as_deref() {
            for item in items.iter().rev() {
                self.0
                    .driver
                    .push_step(LowerStep::AttachAndUnion { parent: node });
                self.0
                    .driver
                    .push_step(LowerStep::Query(QueryStep::EnterSelectItem(item)));
            }
        }
        if let Some(lim) = update.limit.as_ref() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(lim, Role::Limit)));
        }
        if !update.order_by.is_empty() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Clause(ClauseStep::EnterOrderByList(
                    &update.order_by,
                )));
        }
        if let Some(selection) = update.selection.as_ref() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Clause(ClauseStep::FinishWhere));
            self.0.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
                selection,
                Role::Condition,
            )));
        }
        if let Some(from_kind) = update.from.as_ref() {
            let tables = match from_kind {
                UpdateTableFromKind::BeforeSet(list) | UpdateTableFromKind::AfterSet(list) => list,
            };
            if !tables.is_empty() {
                self.0
                    .driver
                    .push_step(LowerStep::AttachAndUnion { parent: node });
                self.0
                    .driver
                    .push_step(LowerStep::From(FromStep::EnterFrom(tables)));
            }
        }
        for assign in update.assignments.iter().rev() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
                &assign.value,
                Role::None,
            )));
        }
        self.0
            .driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        self.0
            .driver
            .push_step(LowerStep::From(FromStep::EnterTwj(&update.table)));
    }

    /// Schedule lowering of a `DELETE` statement onto `self.0.driver`.
    fn enter_delete(&mut self, delete: &'a Delete) {
        let span = self.0.ctx.raw_span(delete.delete_token.0.span);
        let node = self.0.ctx.alloc_node(
            Node::DeleteStmt,
            Role::None,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        self.0.driver.push_step(LowerStep::EmitNode(node));
        if let Some(items) = delete.returning.as_deref() {
            for item in items.iter().rev() {
                self.0
                    .driver
                    .push_step(LowerStep::AttachAndUnion { parent: node });
                self.0
                    .driver
                    .push_step(LowerStep::Query(QueryStep::EnterSelectItem(item)));
            }
        }
        if let Some(lim) = delete.limit.as_ref() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(lim, Role::Limit)));
        }
        if !delete.order_by.is_empty() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Clause(ClauseStep::EnterOrderByList(
                    &delete.order_by,
                )));
        }
        if let Some(selection) = delete.selection.as_ref() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Clause(ClauseStep::FinishWhere));
            self.0.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
                selection,
                Role::Condition,
            )));
        }
        if let Some(using) = delete.using.as_deref()
            && !using.is_empty()
        {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::From(FromStep::EnterFrom(using)));
        }
        let from_tables = match &delete.from {
            FromTable::WithFromKeyword(list) | FromTable::WithoutKeyword(list) => list,
        };
        if !from_tables.is_empty() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::From(FromStep::EnterFrom(from_tables)));
        }
    }

    /// Schedule lowering of a `CREATE TABLE` statement (including optional `AS SELECT` query).
    fn enter_create_table(&mut self, table: &'a CreateTable) {
        let name_span = self.0.ctx.object_name_span(&table.name);
        let span = match self.0.ctx.scan_prev_keyword(
            name_span.start,
            SqlLabel(KW_CREATE),
            TokenLookback(8_usize),
        ) {
            SpanLookup::Found(kw) => LowerCtx::union_spans(kw, name_span),
            SpanLookup::Absent => name_span,
        };
        let ObjectNames { simple, qualified } = self.0.ctx.intern_object_name(&table.name);
        let node = self.0.ctx.alloc_node(
            Node::CreateTableStmt,
            Role::None,
            span,
            NodeOperator::Absent,
            simple,
            qualified,
        );
        self.0.driver.push_step(LowerStep::EmitNode(node));
        if let Some(query) = table.query.as_ref() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Query(QueryStep::EnterQuery(query, Role::Body)));
        }
    }

    /// Schedule lowering of a `CREATE VIEW` statement onto `self.0.driver`.
    fn enter_create_view(&mut self, view: &'a CreateView) {
        let name_span = self.0.ctx.object_name_span(&view.name);
        let span = match self.0.ctx.scan_prev_keyword(
            name_span.start,
            SqlLabel(KW_CREATE),
            TokenLookback(8_usize),
        ) {
            SpanLookup::Found(kw) => LowerCtx::union_spans(kw, name_span),
            SpanLookup::Absent => name_span,
        };
        let ObjectNames { simple, qualified } = self.0.ctx.intern_object_name(&view.name);
        let node = self.0.ctx.alloc_node(
            Node::CreateViewStmt,
            Role::None,
            span,
            NodeOperator::Absent,
            simple,
            qualified,
        );
        self.0.driver.push_step(LowerStep::EmitNode(node));
        self.0
            .driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        self.0
            .driver
            .push_step(LowerStep::Query(QueryStep::EnterQuery(
                &view.query,
                Role::Body,
            )));
    }

    /// Lower an `ALTER TABLE` statement leaf directly onto `self.0.driver.results`.
    fn enter_alter_table(&mut self, alter: &AlterTable) {
        let name_span = self.0.ctx.object_name_span(&alter.name);
        let mut span =
            LowerCtx::union_spans(name_span, self.0.ctx.raw_span(alter.end_token.0.span));
        if let SpanLookup::Found(kw) =
            self.0
                .ctx
                .scan_prev_keyword(span.start, SqlLabel(KW_ALTER), TokenLookback(4_usize))
        {
            span = LowerCtx::union_spans(kw, span);
        }
        let ObjectNames { simple, qualified } = self.0.ctx.intern_object_name(&alter.name);
        let node = self.0.ctx.alloc_node(
            Node::AlterTableStmt,
            Role::None,
            span,
            NodeOperator::Absent,
            simple,
            qualified,
        );
        self.0.driver.push_node(node);
    }
}
