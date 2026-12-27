//! Top-level SQL script and DML/DDL statement lowering over `sqlparser`.

use super::super::constants::{KW_ALTER, KW_CREATE};
use super::super::schemas;
use super::super::types::{
    DecodedRange, LowerError, ObjectNames, SpanLookup, SqlLabel, SqlSource, SqlStorage,
    TokenLookback,
};
use super::builder::LowerCtx;
use super::lower_driver::{LowerDriver, LowerStep};
use super::lower_expr::ExprStep;
use super::lower_from::FromStep;
use super::lower_query::QueryStep;
use super::lower_query_clauses::ClauseStep;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, NodeOperator};
use ryo_language::{ByteSpan, Offset};
use sqlparser::ast::{
    AlterTable, CreateTable, CreateView, Delete, FromTable, Insert, Statement, TableObject, Update,
    UpdateTableFromKind,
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

/// Schedule lowering of one top-level `Statement` onto `driver`.
pub(super) fn enter_statement<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    stmt: &'a Statement,
) {
    if let Statement::Query(query) = stmt {
        driver.push_step(LowerStep::Query(QueryStep::EnterQuery(query, Role::None)));
    } else if let Statement::Insert(insert) = stmt {
        enter_insert(ctx, driver, insert);
    } else if let Statement::Update(update) = stmt {
        enter_update(ctx, driver, update);
    } else if let Statement::Delete(delete) = stmt {
        enter_delete(ctx, driver, delete);
    } else if let Statement::CreateTable(table) = stmt {
        enter_create_table(ctx, driver, table);
    } else if let Statement::CreateView(view) = stmt {
        enter_create_view(ctx, driver, view);
    } else if let Statement::AlterTable(alter) = stmt {
        enter_alter_table(ctx, driver, alter);
    } else {
        let span = ByteSpan {
            start: ctx.bom,
            end: ctx.bom,
        };
        let node = ctx.alloc_node(
            Node::OtherStmt,
            Role::None,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        driver.push_node(node);
    }
}

/// Schedule lowering of an `INSERT` statement onto `driver`.
fn enter_insert<'a>(ctx: &mut LowerCtx<'_>, driver: &mut LowerDriver<'a>, insert: &'a Insert) {
    let mut span = ctx.raw_span(insert.insert_token.0.span);
    match &insert.table {
        TableObject::TableName(name) => {
            span = LowerCtx::union_spans(span, ctx.object_name_span(name));
        }
        TableObject::TableFunction(func) => {
            span = LowerCtx::union_spans(span, ctx.object_name_span(&func.name));
        }
        TableObject::TableQuery(_) => {}
    }
    for col in &insert.columns {
        span = LowerCtx::union_spans(span, ctx.object_name_span(col));
    }
    let node = ctx.alloc_node(
        Node::InsertStmt,
        Role::None,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    driver.push_step(LowerStep::EmitNode(node));
    if let Some(source_query) = insert.source.as_ref() {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Query(QueryStep::EnterQuery(
            source_query,
            Role::Body,
        )));
    }
    if let TableObject::TableQuery(target_query) = &insert.table {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Query(QueryStep::EnterQuery(
            target_query,
            Role::Relation,
        )));
    }
}

/// Schedule lowering of an `UPDATE` statement onto `driver`.
fn enter_update<'a>(ctx: &mut LowerCtx<'_>, driver: &mut LowerDriver<'a>, update: &'a Update) {
    let span = ctx.raw_span(update.update_token.0.span);
    let node = ctx.alloc_node(
        Node::UpdateStmt,
        Role::None,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    driver.push_step(LowerStep::EmitNode(node));
    if let Some(selection) = update.selection.as_ref() {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Clause(ClauseStep::FinishWhere));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            selection,
            Role::Condition,
        )));
    }
    if let Some(from_kind) = update.from.as_ref() {
        let tables = match from_kind {
            UpdateTableFromKind::BeforeSet(list) | UpdateTableFromKind::AfterSet(list) => list,
        };
        if !tables.is_empty() {
            driver.push_step(LowerStep::AttachAndUnion { parent: node });
            driver.push_step(LowerStep::From(FromStep::EnterFrom(tables)));
        }
    }
    for assign in update.assignments.iter().rev() {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            &assign.value,
            Role::None,
        )));
    }
    driver.push_step(LowerStep::AttachAndUnion { parent: node });
    driver.push_step(LowerStep::From(FromStep::EnterTwj(&update.table)));
}

/// Schedule lowering of a `DELETE` statement onto `driver`.
fn enter_delete<'a>(ctx: &mut LowerCtx<'_>, driver: &mut LowerDriver<'a>, delete: &'a Delete) {
    let span = ctx.raw_span(delete.delete_token.0.span);
    let node = ctx.alloc_node(
        Node::DeleteStmt,
        Role::None,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    driver.push_step(LowerStep::EmitNode(node));
    if let Some(selection) = delete.selection.as_ref() {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Clause(ClauseStep::FinishWhere));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            selection,
            Role::Condition,
        )));
    }
    let from_tables = match &delete.from {
        FromTable::WithFromKeyword(list) | FromTable::WithoutKeyword(list) => list,
    };
    if !from_tables.is_empty() {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::From(FromStep::EnterFrom(from_tables)));
    }
}

/// Schedule lowering of a `CREATE TABLE` statement (including optional `AS SELECT` query).
fn enter_create_table<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    table: &'a CreateTable,
) {
    let name_span = ctx.object_name_span(&table.name);
    let span =
        match ctx.scan_prev_keyword(name_span.start, SqlLabel(KW_CREATE), TokenLookback(8_usize)) {
            SpanLookup::Found(kw) => LowerCtx::union_spans(kw, name_span),
            SpanLookup::Absent => name_span,
        };
    let ObjectNames { simple, qualified } = ctx.intern_object_name(&table.name);
    let node = ctx.alloc_node(
        Node::CreateTableStmt,
        Role::None,
        span,
        NodeOperator::Absent,
        simple,
        qualified,
    );
    driver.push_step(LowerStep::EmitNode(node));
    if let Some(query) = table.query.as_ref() {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Query(QueryStep::EnterQuery(query, Role::Body)));
    }
}

/// Schedule lowering of a `CREATE VIEW` statement onto `driver`.
fn enter_create_view<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    view: &'a CreateView,
) {
    let name_span = ctx.object_name_span(&view.name);
    let span =
        match ctx.scan_prev_keyword(name_span.start, SqlLabel(KW_CREATE), TokenLookback(8_usize)) {
            SpanLookup::Found(kw) => LowerCtx::union_spans(kw, name_span),
            SpanLookup::Absent => name_span,
        };
    let ObjectNames { simple, qualified } = ctx.intern_object_name(&view.name);
    let node = ctx.alloc_node(
        Node::CreateViewStmt,
        Role::None,
        span,
        NodeOperator::Absent,
        simple,
        qualified,
    );
    driver.push_step(LowerStep::EmitNode(node));
    driver.push_step(LowerStep::AttachAndUnion { parent: node });
    driver.push_step(LowerStep::Query(QueryStep::EnterQuery(
        &view.query,
        Role::Body,
    )));
}

/// Lower an `ALTER TABLE` statement leaf directly onto `driver.results`.
fn enter_alter_table(ctx: &mut LowerCtx<'_>, driver: &mut LowerDriver<'_>, alter: &AlterTable) {
    let name_span = ctx.object_name_span(&alter.name);
    let mut span = LowerCtx::union_spans(name_span, ctx.raw_span(alter.end_token.0.span));
    if let SpanLookup::Found(kw) =
        ctx.scan_prev_keyword(span.start, SqlLabel(KW_ALTER), TokenLookback(4_usize))
    {
        span = LowerCtx::union_spans(kw, span);
    }
    let ObjectNames { simple, qualified } = ctx.intern_object_name(&alter.name);
    let node = ctx.alloc_node(
        Node::AlterTableStmt,
        Role::None,
        span,
        NodeOperator::Absent,
        simple,
        qualified,
    );
    driver.push_node(node);
}
