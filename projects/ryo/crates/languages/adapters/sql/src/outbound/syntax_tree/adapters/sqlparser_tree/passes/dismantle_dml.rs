//! Iterative DML, `SET`, and `CREATE FUNCTION` dismantlers supporting `dismantle_stmt`.

use super::dismantle::DismantleItem;
use super::dismantle_type::dismantle_sql_option;
use sqlparser::ast::{
    CreateFunction, CreateFunctionBody, Delete, Expr, FromTable, FunctionReturnType, Insert, Merge,
    MergeAction, MergeInsertKind, MergeUpdateKind, OnConflictAction, OnInsert, OutputClause, Set,
    TableObject, Update, UpdateTableFromKind,
};

/// Push one expression onto `wl`.
pub(super) fn push_expr(expr: Expr, wl: &mut Vec<DismantleItem>) {
    wl.push(DismantleItem::Expr(Box::new(expr)));
}

/// Push all expressions in `exprs` onto `wl`.
pub(super) fn push_exprs(exprs: Vec<Expr>, wl: &mut Vec<DismantleItem>) {
    for expr in exprs {
        push_expr(expr, wl);
    }
}

/// Push nested AST children of an `Insert` statement onto `wl`.
pub(super) fn dismantle_insert(insert: Insert, wl: &mut Vec<DismantleItem>) {
    match insert.table {
        TableObject::TableName(_) => {}
        TableObject::TableFunction(func) => wl.push(DismantleItem::Function(Box::new(func))),
        TableObject::TableQuery(query) => wl.push(DismantleItem::Query(query)),
    }
    if let Some(source) = insert.source {
        wl.push(DismantleItem::Query(source));
    }
    for assign in insert.assignments {
        push_expr(assign.value, wl);
    }
    if let Some(on) = insert.on {
        if let OnInsert::DuplicateKeyUpdate(assigns) = on {
            for assign in assigns {
                push_expr(assign.value, wl);
            }
        } else if let OnInsert::OnConflict(conflict) = on {
            if let OnConflictAction::DoUpdate(do_upd) = conflict.action {
                for assign in do_upd.assignments {
                    push_expr(assign.value, wl);
                }
                if let Some(sel) = do_upd.selection {
                    push_expr(sel, wl);
                }
            }
        } else {
            // `OnInsert` is `#[non_exhaustive]` in `sqlparser`; all 0.64 variants are handled above.
        }
    }
    if let Some(items) = insert.returning {
        for item in items {
            wl.push(DismantleItem::SelectItem(Box::new(item)));
        }
    }
    if let Some(parts) = insert.partitioned {
        push_exprs(parts, wl);
    }
}

/// Push nested AST children of an `Update` statement onto `wl`.
pub(super) fn dismantle_update(update: Update, wl: &mut Vec<DismantleItem>) {
    wl.push(DismantleItem::TableWithJoins(Box::new(update.table)));
    for assign in update.assignments {
        push_expr(assign.value, wl);
    }
    if let Some(from_kind) = update.from {
        let tables = match from_kind {
            UpdateTableFromKind::BeforeSet(list) | UpdateTableFromKind::AfterSet(list) => list,
        };
        for twj in tables {
            wl.push(DismantleItem::TableWithJoins(Box::new(twj)));
        }
    }
    if let Some(sel) = update.selection {
        push_expr(sel, wl);
    }
    if let Some(items) = update.returning {
        for item in items {
            wl.push(DismantleItem::SelectItem(Box::new(item)));
        }
    }
    for ord in update.order_by {
        wl.push(DismantleItem::OrderByExpr(Box::new(ord)));
    }
    if let Some(lim) = update.limit {
        push_expr(lim, wl);
    }
}

/// Push nested AST children of a `Delete` statement onto `wl`.
pub(super) fn dismantle_delete(delete: Delete, wl: &mut Vec<DismantleItem>) {
    let from_tables = match delete.from {
        FromTable::WithFromKeyword(list) | FromTable::WithoutKeyword(list) => list,
    };
    for twj in from_tables {
        wl.push(DismantleItem::TableWithJoins(Box::new(twj)));
    }
    if let Some(using) = delete.using {
        for twj in using {
            wl.push(DismantleItem::TableWithJoins(Box::new(twj)));
        }
    }
    if let Some(sel) = delete.selection {
        push_expr(sel, wl);
    }
    if let Some(items) = delete.returning {
        for item in items {
            wl.push(DismantleItem::SelectItem(Box::new(item)));
        }
    }
    for ord in delete.order_by {
        wl.push(DismantleItem::OrderByExpr(Box::new(ord)));
    }
    if let Some(lim) = delete.limit {
        push_expr(lim, wl);
    }
}

/// Push nested AST children of a `Merge` statement onto `wl`.
pub(super) fn dismantle_merge(merge: Merge, wl: &mut Vec<DismantleItem>) {
    wl.push(DismantleItem::TableFactor(Box::new(merge.table)));
    wl.push(DismantleItem::TableFactor(Box::new(merge.source)));
    wl.push(DismantleItem::Expr(merge.on));
    for clause in merge.clauses {
        if let Some(pred) = clause.predicate {
            push_expr(pred, wl);
        }
        match clause.action {
            MergeAction::Insert(ins) => {
                if let Some(pred) = ins.insert_predicate {
                    push_expr(pred, wl);
                }
                if let MergeInsertKind::Values(vals) = ins.kind {
                    wl.extend(
                        vals.rows
                            .into_iter()
                            .flat_map(|row| row.content)
                            .map(|expr| DismantleItem::Expr(Box::new(expr))),
                    );
                }
            }
            MergeAction::Update(upd) => {
                if let MergeUpdateKind::Set(assigns) = upd.kind {
                    wl.extend(
                        assigns
                            .into_iter()
                            .map(|assign| DismantleItem::Expr(Box::new(assign.value))),
                    );
                }
                if let Some(pred) = upd.update_predicate {
                    push_expr(pred, wl);
                }
                if let Some(pred) = upd.delete_predicate {
                    push_expr(pred, wl);
                }
            }
            MergeAction::Delete { .. } | MergeAction::DoNothing { .. } => {}
        }
    }
    if let Some(output) = merge.output {
        let items = match output {
            OutputClause::Output { select_items, .. }
            | OutputClause::Returning { select_items, .. } => select_items,
        };
        for item in items {
            wl.push(DismantleItem::SelectItem(Box::new(item)));
        }
    }
}

/// Push nested expressions inside a `Set` statement onto `wl`.
pub(super) fn dismantle_set(set: Set, wl: &mut Vec<DismantleItem>) {
    match set {
        Set::SingleAssignment { values, .. } | Set::ParenthesizedAssignments { values, .. } => {
            push_exprs(values, wl);
        }
        Set::MultipleAssignments { assignments } => {
            for assign in assignments {
                push_expr(assign.value, wl);
            }
        }
        Set::SetTimeZone { value, .. } => push_expr(value, wl),
        Set::SetSessionAuthorization(_)
        | Set::SetSessionParam(_)
        | Set::SetRole { .. }
        | Set::SetNames { .. }
        | Set::SetNamesDefault {}
        | Set::SetTransaction { .. } => {}
    }
}

/// Push nested AST children of `CreateFunction` onto `wl`.
pub(super) fn dismantle_create_function(func: CreateFunction, wl: &mut Vec<DismantleItem>) {
    if let Some(args) = func.args {
        for arg in args {
            wl.push(DismantleItem::DataType(Box::new(arg.data_type)));
            if let Some(def) = arg.default_expr {
                push_expr(def, wl);
            }
        }
    }
    if let Some(ret) = func.return_type {
        match ret {
            FunctionReturnType::DataType(dt) | FunctionReturnType::SetOf(dt) => {
                wl.push(DismantleItem::DataType(Box::new(dt)));
            }
        }
    }
    if let Some(body) = func.function_body {
        match body {
            CreateFunctionBody::AsBeforeOptions { body, link_symbol } => {
                push_expr(body, wl);
                if let Some(sym) = link_symbol {
                    push_expr(sym, wl);
                }
            }
            CreateFunctionBody::AsAfterOptions(expr)
            | CreateFunctionBody::Return(expr)
            | CreateFunctionBody::AsReturnExpr(expr) => push_expr(expr, wl),
            CreateFunctionBody::AsBeginEnd(be) | CreateFunctionBody::BeginAtomic(be) => {
                for stmt in be.statements {
                    wl.push(DismantleItem::Statement(Box::new(stmt)));
                }
            }
            CreateFunctionBody::AsReturnSelect(sel) => {
                wl.push(DismantleItem::Select(Box::new(sel)));
            }
        }
    }
    if let Some(opts) = func.options {
        for opt in opts {
            dismantle_sql_option(opt, wl);
        }
    }
}
