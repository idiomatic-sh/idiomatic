//! Top-level SQL script and DML/DDL statement lowering over `sqlparser`.

use super::super::schemas;
use super::super::types::{DecodedRange, ObjectNames, SqlNode, SqlSource, SqlStorage};
use super::builder::LowerCtx;
use super::lower_expr;
use super::lower_query::{self, QueryLowerer};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, NodeOperator};
use ryo_language::{ByteSpan, Offset};
use sqlparser::ast::{
    AlterTable, CreateTable, CreateView, Delete, FromTable, Insert, Spanned as _, Statement,
    Update, UpdateTableFromKind,
};

/// Lower a parsed list of `sqlparser::ast::Statement` values into `storage.nodes`.
pub(in super::super) fn lower_script(
    statements: &[Statement],
    source: SqlSource<'_>,
    bom: Offset,
    storage: &mut SqlStorage,
) -> KindMask {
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
    for stmt in statements {
        let child = lower_statement(&mut ctx, stmt);
        ctx.attach_child(root, child);
    }
    ctx.present_nodes
}

/// Lower one top-level `Statement`.
fn lower_statement(ctx: &mut LowerCtx<'_>, stmt: &Statement) -> SqlNode {
    if let Statement::Query(query) = stmt {
        lower_query::lower_query(ctx, query, Role::None)
    } else if let Statement::Insert(insert) = stmt {
        lower_insert(ctx, insert)
    } else if let Statement::Update(update) = stmt {
        lower_update(ctx, update)
    } else if let Statement::Delete(delete) = stmt {
        lower_delete(ctx, delete)
    } else if let Statement::CreateTable(table) = stmt {
        lower_create_table(ctx, table)
    } else if let Statement::CreateView(view) = stmt {
        lower_create_view(ctx, view)
    } else if let Statement::AlterTable(alter) = stmt {
        lower_alter_table(ctx, alter)
    } else {
        let span = ctx.raw_span(stmt.span());
        ctx.alloc_node(
            Node::OtherStmt,
            Role::None,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        )
    }
}

/// Lower an `INSERT` statement.
fn lower_insert(ctx: &mut LowerCtx<'_>, insert: &Insert) -> SqlNode {
    let span = ctx.raw_span(insert.span());
    let node = ctx.alloc_node(
        Node::InsertStmt,
        Role::None,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    if let Some(source_query) = insert.source.as_ref() {
        let child = lower_query::lower_query(ctx, source_query, Role::Body);
        ctx.attach_child(node, child);
    }
    node
}

/// Lower an `UPDATE` statement.
fn lower_update(ctx: &mut LowerCtx<'_>, update: &Update) -> SqlNode {
    let span = ctx.raw_span(update.span());
    let node = ctx.alloc_node(
        Node::UpdateStmt,
        Role::None,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    let target = lower_query::lower_table_with_joins(ctx, &update.table);
    ctx.attach_child(node, target);
    for assign in &update.assignments {
        let val = lower_expr::lower_expr::<QueryLowerer>(ctx, &assign.value, Role::None);
        ctx.attach_child(node, val);
    }
    if let Some(from_kind) = update.from.as_ref() {
        let tables = match from_kind {
            UpdateTableFromKind::BeforeSet(list) | UpdateTableFromKind::AfterSet(list) => list,
        };
        if !tables.is_empty() {
            let from_node = lower_query::lower_from_clause(ctx, tables);
            ctx.attach_child(node, from_node);
        }
    }
    if let Some(selection) = update.selection.as_ref() {
        let where_node = lower_query::lower_where_clause(ctx, selection);
        ctx.attach_child(node, where_node);
    }
    node
}

/// Lower a `DELETE` statement.
fn lower_delete(ctx: &mut LowerCtx<'_>, delete: &Delete) -> SqlNode {
    let span = ctx.raw_span(delete.span());
    let node = ctx.alloc_node(
        Node::DeleteStmt,
        Role::None,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    let from_tables = match &delete.from {
        FromTable::WithFromKeyword(list) | FromTable::WithoutKeyword(list) => list,
    };
    if !from_tables.is_empty() {
        let from_node = lower_query::lower_from_clause(ctx, from_tables);
        ctx.attach_child(node, from_node);
    }
    if let Some(selection) = delete.selection.as_ref() {
        let where_node = lower_query::lower_where_clause(ctx, selection);
        ctx.attach_child(node, where_node);
    }
    node
}

/// Lower a `CREATE TABLE` statement (including optional `AS SELECT` query).
fn lower_create_table(ctx: &mut LowerCtx<'_>, table: &CreateTable) -> SqlNode {
    let span = ctx.raw_span(table.span());
    let ObjectNames { simple, qualified } = ctx.intern_object_name(&table.name);
    let node = ctx.alloc_node(
        Node::CreateTableStmt,
        Role::None,
        span,
        NodeOperator::Absent,
        simple,
        qualified,
    );
    if let Some(query) = table.query.as_ref() {
        let child = lower_query::lower_query(ctx, query, Role::Body);
        ctx.attach_child(node, child);
    }
    node
}

/// Lower a `CREATE VIEW` statement.
fn lower_create_view(ctx: &mut LowerCtx<'_>, view: &CreateView) -> SqlNode {
    let span = ctx.raw_span(view.span());
    let ObjectNames { simple, qualified } = ctx.intern_object_name(&view.name);
    let node = ctx.alloc_node(
        Node::CreateViewStmt,
        Role::None,
        span,
        NodeOperator::Absent,
        simple,
        qualified,
    );
    let body = lower_query::lower_query(ctx, &view.query, Role::Body);
    ctx.attach_child(node, body);
    node
}

/// Lower an `ALTER TABLE` statement.
fn lower_alter_table(ctx: &mut LowerCtx<'_>, alter: &AlterTable) -> SqlNode {
    let span = ctx.raw_span(alter.span());
    let ObjectNames { simple, qualified } = ctx.intern_object_name(&alter.name);
    ctx.alloc_node(
        Node::AlterTableStmt,
        Role::None,
        span,
        NodeOperator::Absent,
        simple,
        qualified,
    )
}
