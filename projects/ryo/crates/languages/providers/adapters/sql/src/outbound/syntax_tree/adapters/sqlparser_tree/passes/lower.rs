//! Primary DML/DDL statement lowering (`INSERT`, `UPDATE`, `DELETE`, `CREATE TABLE/VIEW`, `ALTER TABLE`).

use super::super::constants::{KW_ALTER, KW_CREATE};
use super::super::types::{
    DecodedRange, ObjectNames, SpanLookup, SqlLabel, SqlNode, TokenLookback,
};
use super::builder::SqlLowerCtx;
use super::lower_expr_other;
use super::lower_state::{ClauseStep, ExprStep, FromStep, LowerStep, Lowerer, QueryStep};
use super::lower_stmt;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use sqlparser::ast::{
    AlterTable, CreateTable, CreateView, Delete, FromTable, Insert, OnConflictAction, OnInsert,
    Statement, TableObject, Update, UpdateTableFromKind,
};

/// Schedule lowering of one top-level or nested `Statement` onto `lo.driver`.
pub(super) fn enter_statement<'a>(lo: &mut Lowerer<'a, '_, '_>, stmt: &'a Statement) {
    if let Statement::Query(query) = stmt {
        lo.driver
            .push_step(LowerStep::Query(QueryStep::EnterQuery(query, Role::None)));
    } else if let Statement::Insert(insert) = stmt {
        enter_insert(lo, insert);
    } else if let Statement::Update(update) = stmt {
        enter_update(lo, update);
    } else if let Statement::Delete(delete) = stmt {
        enter_delete(lo, delete);
    } else if let Statement::CreateTable(table) = stmt {
        enter_create_table(lo, table);
    } else if let Statement::CreateView(view) = stmt {
        enter_create_view(lo, view);
    } else if let Statement::AlterTable(alter) = stmt {
        enter_alter_table(lo, alter);
    } else {
        lower_stmt::enter_other_statement(lo, stmt);
    }
}

/// Schedule lowering of an `INSERT` statement's `ON DUPLICATE KEY` / `ON CONFLICT` clause.
pub(super) fn enter_insert_on<'a>(lo: &mut Lowerer<'a, '_, '_>, node: SqlNode, on: &'a OnInsert) {
    if let OnInsert::DuplicateKeyUpdate(assigns) = on {
        for assign in assigns.iter().rev() {
            lo.driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            lo.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
                &assign.value,
                Role::None,
            )));
        }
    } else if let OnInsert::OnConflict(conflict) = on
        && let OnConflictAction::DoUpdate(do_upd) = &conflict.action
    {
        if let Some(sel) = do_upd.selection.as_ref() {
            lo.driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            lo.driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(sel, Role::Condition)));
        }
        for assign in do_upd.assignments.iter().rev() {
            lo.driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            lo.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
                &assign.value,
                Role::None,
            )));
        }
    } else {
        // `OnInsert` is `#[non_exhaustive]` in `sqlparser`; all 0.64 variants are handled above.
    }
}

/// Schedule lowering of an `INSERT` statement onto `lo.driver`.
pub(super) fn enter_insert<'a>(lo: &mut Lowerer<'a, '_, '_>, insert: &'a Insert) {
    let mut span = lo.ctx.raw_span(insert.insert_token.0.span);
    match &insert.table {
        TableObject::TableName(name) => {
            span = SqlLowerCtx::union_spans(span, lo.ctx.object_name_span(name));
        }
        TableObject::TableFunction(func) => {
            span = SqlLowerCtx::union_spans(span, lo.ctx.object_name_span(&func.name));
        }
        TableObject::TableQuery(_) => {}
    }
    for col in &insert.columns {
        span = SqlLowerCtx::union_spans(span, lo.ctx.object_name_span(col));
    }
    let node = lo.ctx.alloc_node(
        Node::InsertStmt,
        Role::None,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.driver.push_step(LowerStep::EmitNode(node));
    for item in insert.returning.iter().flatten().rev() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Query(QueryStep::EnterSelectItem(item)));
    }
    if let Some(on) = insert.on.as_ref() {
        enter_insert_on(lo, node, on);
    }
    for assign in insert.assignments.iter().rev() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            &assign.value,
            Role::None,
        )));
    }
    if let Some(source_query) = insert.source.as_ref() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver.push_step(LowerStep::Query(QueryStep::EnterQuery(
            source_query,
            Role::Body,
        )));
    }
    for expr in insert.partitioned.iter().flatten().rev() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::None)));
    }
    match &insert.table {
        TableObject::TableName(_) => {}
        TableObject::TableFunction(func) => {
            lo.driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            lower_expr_other::enter_function(lo, func, Role::Relation);
        }
        TableObject::TableQuery(target_query) => {
            lo.driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            lo.driver.push_step(LowerStep::Query(QueryStep::EnterQuery(
                target_query,
                Role::Relation,
            )));
        }
    }
}

/// Schedule lowering of an `UPDATE` statement onto `lo.driver`.
pub(super) fn enter_update<'a>(lo: &mut Lowerer<'a, '_, '_>, update: &'a Update) {
    let span = lo.ctx.raw_span(update.update_token.0.span);
    let node = lo.ctx.alloc_node(
        Node::UpdateStmt,
        Role::None,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.driver.push_step(LowerStep::EmitNode(node));
    if let Some(items) = update.returning.as_deref() {
        for item in items.iter().rev() {
            lo.driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            lo.driver
                .push_step(LowerStep::Query(QueryStep::EnterSelectItem(item)));
        }
    }
    if let Some(lim) = update.limit.as_ref() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(lim, Role::Limit)));
    }
    if !update.order_by.is_empty() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Clause(ClauseStep::EnterOrderByList(
                &update.order_by,
            )));
    }
    if let Some(selection) = update.selection.as_ref() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Clause(ClauseStep::FinishWhere));
        lo.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            selection,
            Role::Condition,
        )));
    }
    if let Some(from_kind) = update.from.as_ref() {
        let tables = match from_kind {
            UpdateTableFromKind::BeforeSet(list) | UpdateTableFromKind::AfterSet(list) => list,
        };
        if !tables.is_empty() {
            lo.driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            lo.driver
                .push_step(LowerStep::From(FromStep::EnterFrom(tables)));
        }
    }
    for assign in update.assignments.iter().rev() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            &assign.value,
            Role::None,
        )));
    }
    lo.driver
        .push_step(LowerStep::AttachAndUnion { parent: node });
    lo.driver
        .push_step(LowerStep::From(FromStep::EnterTwj(&update.table)));
}

/// Schedule lowering of a `DELETE` statement onto `lo.driver`.
pub(super) fn enter_delete<'a>(lo: &mut Lowerer<'a, '_, '_>, delete: &'a Delete) {
    let span = lo.ctx.raw_span(delete.delete_token.0.span);
    let node = lo.ctx.alloc_node(
        Node::DeleteStmt,
        Role::None,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.driver.push_step(LowerStep::EmitNode(node));
    if let Some(items) = delete.returning.as_deref() {
        for item in items.iter().rev() {
            lo.driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            lo.driver
                .push_step(LowerStep::Query(QueryStep::EnterSelectItem(item)));
        }
    }
    if let Some(lim) = delete.limit.as_ref() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(lim, Role::Limit)));
    }
    if !delete.order_by.is_empty() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Clause(ClauseStep::EnterOrderByList(
                &delete.order_by,
            )));
    }
    if let Some(selection) = delete.selection.as_ref() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Clause(ClauseStep::FinishWhere));
        lo.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            selection,
            Role::Condition,
        )));
    }
    if let Some(using) = delete.using.as_deref()
        && !using.is_empty()
    {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::From(FromStep::EnterFrom(using)));
    }
    let from_tables = match &delete.from {
        FromTable::WithFromKeyword(list) | FromTable::WithoutKeyword(list) => list,
    };
    if !from_tables.is_empty() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::From(FromStep::EnterFrom(from_tables)));
    }
}

/// Schedule lowering of a `CREATE TABLE` statement (including optional `AS SELECT` query).
pub(super) fn enter_create_table<'a>(lo: &mut Lowerer<'a, '_, '_>, table: &'a CreateTable) {
    let name_span = lo.ctx.object_name_span(&table.name);
    let span =
        match lo
            .ctx
            .scan_prev_keyword(name_span.start, SqlLabel(KW_CREATE), TokenLookback(8_usize))
        {
            SpanLookup::Found(kw) => SqlLowerCtx::union_spans(kw, name_span),
            SpanLookup::Absent => name_span,
        };
    let ObjectNames { simple, qualified } = lo.ctx.intern_object_name(&table.name);
    let node = lo.ctx.alloc_node(
        Node::CreateTableStmt,
        Role::None,
        span,
        NodeOperator::Absent,
        simple,
        qualified,
    );
    lo.driver.push_step(LowerStep::EmitNode(node));
    if let Some(query) = table.query.as_ref() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Query(QueryStep::EnterQuery(query, Role::Body)));
    }
}

/// Schedule lowering of a `CREATE VIEW` statement onto `lo.driver`.
pub(super) fn enter_create_view<'a>(lo: &mut Lowerer<'a, '_, '_>, view: &'a CreateView) {
    let name_span = lo.ctx.object_name_span(&view.name);
    let span =
        match lo
            .ctx
            .scan_prev_keyword(name_span.start, SqlLabel(KW_CREATE), TokenLookback(8_usize))
        {
            SpanLookup::Found(kw) => SqlLowerCtx::union_spans(kw, name_span),
            SpanLookup::Absent => name_span,
        };
    let ObjectNames { simple, qualified } = lo.ctx.intern_object_name(&view.name);
    let node = lo.ctx.alloc_node(
        Node::CreateViewStmt,
        Role::None,
        span,
        NodeOperator::Absent,
        simple,
        qualified,
    );
    lo.driver.push_step(LowerStep::EmitNode(node));
    lo.driver
        .push_step(LowerStep::AttachAndUnion { parent: node });
    lo.driver.push_step(LowerStep::Query(QueryStep::EnterQuery(
        &view.query,
        Role::Body,
    )));
}

/// Lower an `ALTER TABLE` statement leaf directly onto `lo.driver.results`.
pub(super) fn enter_alter_table(lo: &mut Lowerer<'_, '_, '_>, alter: &AlterTable) {
    let name_span = lo.ctx.object_name_span(&alter.name);
    let mut span = SqlLowerCtx::union_spans(name_span, lo.ctx.raw_span(alter.end_token.0.span));
    if let SpanLookup::Found(kw) =
        lo.ctx
            .scan_prev_keyword(span.start, SqlLabel(KW_ALTER), TokenLookback(4_usize))
    {
        span = SqlLowerCtx::union_spans(kw, span);
    }
    let ObjectNames { simple, qualified } = lo.ctx.intern_object_name(&alter.name);
    let node = lo.ctx.alloc_node(
        Node::AlterTableStmt,
        Role::None,
        span,
        NodeOperator::Absent,
        simple,
        qualified,
    );
    lo.driver.push_node(node);
}
