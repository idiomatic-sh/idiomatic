//! Exhaustive iterative lowering of non-primary SQL `Statement` variants with real spans.
//!
//! Eliminates childless zero-span `OtherStmt` fabrication by lowering every child `Statement`,
//! `Query`, `TableFactor`, `Function`, `SelectItem`, and `Expr` across all `sqlparser::ast::Statement`
//! variants and anchoring every statement node to real source token spans.

use super::super::constants::{
    KW_SET, STMT_KW_ALTER, STMT_KW_ANALYZE, STMT_KW_ASSERT, STMT_KW_ATTACH, STMT_KW_CACHE,
    STMT_KW_CALL, STMT_KW_COPY, STMT_KW_CREATE, STMT_KW_DECLARE, STMT_KW_DESC, STMT_KW_DESCRIBE,
    STMT_KW_DROP, STMT_KW_EXECUTE, STMT_KW_EXPLAIN, STMT_KW_EXPORT, STMT_KW_INSERT, STMT_KW_LOAD,
    STMT_KW_MERGE, STMT_KW_OPTIMIZE, STMT_KW_PREPARE, STMT_KW_TRUNCATE, STMT_KW_UNLOAD,
};
use super::super::schemas;
use super::super::types::{SchemaStmtRef, SqlLabel, SqlNode, TokenLookback};
use super::builder::SqlLowerCtx;
use super::lower_expr_other;
use super::lower_state::{FromStep, LowerStep, Lowerer, QueryStep, ShowFilterRef};
use super::lower_stmt_ddl::{self, NO_NAMES};
use super::lower_stmt_leaves;
use crate::domain::fields::types::Role;
use sqlparser::ast::{
    CopySource, Declare, DeclareAssignment, DescribeAlias, Merge, MergeAction, MergeClause,
    MergeInsertKind, MergeUpdateKind, OutputClause, Set, Statement as St,
};

/// Pattern matching all `CREATE` leaf statements with no child expressions or queries.
macro_rules! match_create_leaves {
    () => {
        St::CreateRole(_)
            | St::CreateSecret { .. }
            | St::CreateServer(_)
            | St::CreateForeignDataWrapper(_)
            | St::CreateUserMapping(_)
            | St::CreateConnector(_)
            | St::CreateOperator(_)
            | St::CreateOperatorFamily(_)
            | St::CreateOperatorClass(_)
            | St::CreateTextSearch(_)
            | St::CreateAggregate(_)
            | St::CreateExtension(_)
            | St::CreateCollation(_)
            | St::CreateWarehouse(_)
            | St::CreateUser(_)
    };
}

/// Pattern matching all `ALTER` leaf statements with no child expressions or queries.
macro_rules! match_alter_leaves {
    () => {
        St::AlterFunction(_)
            | St::AlterType(_)
            | St::AlterCollation(_)
            | St::AlterOperator(_)
            | St::AlterOperatorFamily(_)
            | St::AlterOperatorClass(_)
            | St::AlterTextSearch(_)
            | St::AlterTrigger(_)
            | St::AlterSession { .. }
            | St::AlterDefaultPrivileges(_)
            | St::AlterUser(_)
    };
}

/// Pattern matching all `DROP` leaf statements with no child expressions or queries.
macro_rules! match_drop_leaves {
    () => {
        St::DropFunction(_)
            | St::DropDomain(_)
            | St::DropProcedure { .. }
            | St::DropPolicy(_)
            | St::DropRule(_)
            | St::DropExtension(_)
            | St::DropOperator(_)
            | St::DropOperatorFamily(_)
            | St::DropOperatorClass(_)
            | St::DropTrigger(_)
    };
}

/// Pattern matching keyword-only utility leaf statements routed to `enter_misc_keyword_leaf`.
macro_rules! match_misc_keyword_leaves {
    () => {
        St::Commit { .. }
            | St::Rollback { .. }
            | St::Msck(_)
            | St::Open(_)
            | St::Close { .. }
            | St::Flush { .. }
            | St::Discard { .. }
            | St::ShowVariable { .. }
            | St::ShowProcessList { .. }
            | St::Use(_)
            | St::Grant(_)
            | St::GrantRole(_)
            | St::Deny(_)
            | St::Revoke(_)
            | St::RevokeRole(_)
            | St::Kill { .. }
            | St::Lock(_)
            | St::LockTables { .. }
            | St::UnlockTables
            | St::RenameTable(_)
            | St::List(_)
            | St::Remove(_)
            | St::Vacuum(_)
            | St::Reset(_)
            | St::RefreshMaterializedView(_)
    };
}

/// Pattern matching named or ident-anchored leaf statements routed to `enter_anchored_leaf`.
macro_rules! match_anchored_leaves {
    () => {
        St::Drop { .. }
            | St::CreateDatabase { .. }
            | St::CreateVirtualTable { .. }
            | St::CreateStage { .. }
            | St::CreateFileFormat { .. }
            | St::CreateSequence { .. }
            | St::CreateType { .. }
            | St::CreateForeignTable(_)
            | St::AlterIndex { .. }
            | St::Comment { .. }
            | St::UNCache { .. }
            | St::Pragma { .. }
            | St::ShowCreate { .. }
            | St::Put { .. }
            | St::Install { .. }
            | St::Load { .. }
            | St::AlterRole { .. }
            | St::AlterConnector { .. }
            | St::AttachDuckDBDatabase { .. }
            | St::DetachDuckDBDatabase { .. }
            | St::DropSecret { .. }
            | St::DropConnector { .. }
            | St::Fetch { .. }
            | St::Deallocate { .. }
            | St::Savepoint { .. }
            | St::ReleaseSavepoint { .. }
            | St::LISTEN { .. }
            | St::UNLISTEN { .. }
            | St::NOTIFY { .. }
    };
}

/// Map `DescribeAlias` to its SQL prefix keyword label.
const fn describe_keyword(alias: DescribeAlias) -> SqlLabel {
    match alias {
        DescribeAlias::Explain => SqlLabel(STMT_KW_EXPLAIN),
        DescribeAlias::Describe => SqlLabel(STMT_KW_DESCRIBE),
        DescribeAlias::Desc => SqlLabel(STMT_KW_DESC),
    }
}

/// Allocate an unnamed `OtherStmt` with an empty initial span anchored at `bom`.
pub(super) fn alloc_empty_stmt(
    lo: &mut Lowerer<'_, '_, '_>,
    keyword: SqlLabel,
    lookback: TokenLookback,
) -> SqlNode {
    let init = lower_stmt_ddl::empty_span(lo);
    lower_stmt_ddl::alloc_other_stmt(lo, init, NO_NAMES, keyword, lookback)
}

/// Exhaustively lower every non-primary `Statement` variant with real spans and child subtrees.
pub(super) fn enter_other_statement<'a>(lo: &mut Lowerer<'a, '_, '_>, stmt: &'a St) {
    match stmt {
        St::Query(_)
        | St::Insert(_)
        | St::Update(_)
        | St::Delete(_)
        | St::CreateTable(_)
        | St::CreateView(_)
        | St::AlterTable(_) => {}
        St::Explain { .. }
        | St::ExplainTable { .. }
        | St::Prepare { .. }
        | St::Execute { .. }
        | St::Assert { .. }
        | St::Call(_) => enter_exec_stmt(lo, stmt),
        St::Merge(merge) => enter_merge(lo, merge),
        St::Set(set) => enter_set(lo, set),
        St::CreateFunction(func) => lower_stmt_ddl::enter_create_function(lo, func),
        St::AlterView(view) => lower_stmt_ddl::enter_alter_view(lo, view),
        St::Copy { .. }
        | St::CopyIntoSnowflake { .. }
        | St::Directory { .. }
        | St::Declare { .. }
        | St::Cache { .. }
        | St::Unload { .. }
        | St::ExportData(_) => enter_data_transfer_stmt(lo, stmt),
        St::Analyze(_)
        | St::Truncate(_)
        | St::AttachDatabase { .. }
        | St::OptimizeTable { .. }
        | St::LoadData { .. } => enter_maintenance_stmt(lo, stmt),
        St::Case(_) | St::If(_) | St::While(_) | St::StartTransaction { .. } => {
            lower_stmt_ddl::enter_control_blocks(lo, stmt);
        }
        St::Raise(_)
        | St::RaisError { .. }
        | St::Throw(_)
        | St::Print(_)
        | St::WaitFor(_)
        | St::Return(_) => lower_stmt_ddl::enter_control_exprs(lo, stmt),
        St::CreateProcedure { .. }
        | St::CreateMacro { .. }
        | St::CreateRule(_)
        | St::CreatePolicy(_)
        | St::AlterPolicy(_) => lower_stmt_ddl::enter_ddl_routines(lo, stmt),
        St::CreateTrigger(_) | St::CreateIndex(_) | St::CreateDomain(_) => {
            lower_stmt_ddl::enter_ddl_objects(lo, stmt);
        }
        St::ShowFunctions { filter }
        | St::ShowStatus { filter, .. }
        | St::ShowVariables { filter, .. }
        | St::ShowCollation { filter } => {
            let fref = filter
                .as_ref()
                .map_or(ShowFilterRef::Absent, ShowFilterRef::Present);
            lower_stmt_ddl::enter_show_filter(lo, fref);
        }
        St::ShowCharset(sc) => {
            let fref = sc
                .filter
                .as_ref()
                .map_or(ShowFilterRef::Absent, ShowFilterRef::Present);
            lower_stmt_ddl::enter_show_filter(lo, fref);
        }
        St::ShowColumns { show_options, .. }
        | St::ShowCatalogs { show_options, .. }
        | St::ShowDatabases { show_options, .. }
        | St::ShowSchemas { show_options, .. }
        | St::ShowTables { show_options, .. }
        | St::ShowViews { show_options, .. } => {
            lower_stmt_ddl::enter_show_options(lo, show_options);
        }
        St::ShowObjects(so) => lower_stmt_ddl::enter_show_options(lo, &so.show_options),
        match_anchored_leaves!() => lower_stmt_leaves::enter_anchored_leaf(lo, stmt),
        match_create_leaves!() => {
            lower_stmt_ddl::enter_keyword_leaf(lo, SqlLabel(STMT_KW_CREATE));
        }
        match_alter_leaves!() => {
            lower_stmt_ddl::enter_keyword_leaf(lo, SqlLabel(STMT_KW_ALTER));
        }
        match_drop_leaves!() => {
            lower_stmt_ddl::enter_keyword_leaf(lo, SqlLabel(STMT_KW_DROP));
        }
        match_misc_keyword_leaves!() => lower_stmt_leaves::enter_misc_keyword_leaf(lo, stmt),
        other @ match_schema_stmt_variants!() => match schemas::classify_schema_stmt(other) {
            SchemaStmtRef::AlterLeaf => {
                lower_stmt_ddl::enter_keyword_leaf(lo, SqlLabel(STMT_KW_ALTER));
            }
            SchemaStmtRef::Create {
                name,
                default_collate_spec,
            } => lower_stmt_ddl::enter_create_schema(lo, name, default_collate_spec),
            SchemaStmtRef::Other => {}
        },
    }
}

/// Lower a `Statement::Merge` with target table, source factor, `ON` expr, clauses, and `OUTPUT`.
pub(super) fn enter_merge<'a>(lo: &mut Lowerer<'a, '_, '_>, merge: &'a Merge) {
    let init = lo.ctx.raw_span(merge.merge_token.0.span);
    let node = lower_stmt_ddl::alloc_other_stmt(
        lo,
        init,
        NO_NAMES,
        SqlLabel(STMT_KW_MERGE),
        TokenLookback(4_usize),
    );
    if let Some(output) = merge.output.as_ref() {
        let items = match output {
            OutputClause::Output { select_items, .. }
            | OutputClause::Returning { select_items, .. } => select_items.as_slice(),
        };
        for item in items.iter().rev() {
            lo.driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            lo.driver
                .push_step(LowerStep::Query(QueryStep::EnterSelectItem(item)));
        }
    }
    for clause in merge.clauses.iter().rev() {
        push_merge_clause(lo, node, clause);
    }
    lower_stmt_ddl::push_stmt_expr(lo, node, &merge.on);
    lo.driver
        .push_step(LowerStep::AttachAndUnion { parent: node });
    lo.driver.push_step(LowerStep::From(FromStep::EnterFactor(
        &merge.source,
        Role::Relation,
    )));
    lo.driver
        .push_step(LowerStep::AttachAndUnion { parent: node });
    lo.driver.push_step(LowerStep::From(FromStep::EnterFactor(
        &merge.table,
        Role::Relation,
    )));
}

/// Enqueue all child expressions inside one `MERGE` clause onto `lo.driver`.
pub(super) fn push_merge_clause<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    node: SqlNode,
    clause: &'a MergeClause,
) {
    match &clause.action {
        MergeAction::Insert(ins) => {
            if let Some(pred) = ins.insert_predicate.as_ref() {
                lower_stmt_ddl::push_stmt_expr(lo, node, pred);
            }
            if let MergeInsertKind::Values(vals) = &ins.kind {
                for expr in vals
                    .rows
                    .iter()
                    .rev()
                    .flat_map(|row| row.content.iter().rev())
                {
                    lower_stmt_ddl::push_stmt_expr(lo, node, expr);
                }
            }
        }
        MergeAction::Update(upd) => {
            if let Some(pred) = upd.delete_predicate.as_ref() {
                lower_stmt_ddl::push_stmt_expr(lo, node, pred);
            }
            if let Some(pred) = upd.update_predicate.as_ref() {
                lower_stmt_ddl::push_stmt_expr(lo, node, pred);
            }
            if let MergeUpdateKind::Set(assigns) = &upd.kind {
                for assign in assigns.iter().rev() {
                    lower_stmt_ddl::push_stmt_expr(lo, node, &assign.value);
                }
            }
        }
        MergeAction::Delete { .. } | MergeAction::DoNothing { .. } => {}
    }
    if let Some(pred) = clause.predicate.as_ref() {
        lower_stmt_ddl::push_stmt_expr(lo, node, pred);
    }
}

/// Lower a `Statement::Set` including all assignment value expressions.
pub(super) fn enter_set<'a>(lo: &mut Lowerer<'a, '_, '_>, set: &'a Set) {
    let init = match set {
        Set::SingleAssignment { variable, .. } => lo.ctx.object_name_span(variable),
        Set::ParenthesizedAssignments { variables, .. } => variables.first().map_or_else(
            || lower_stmt_ddl::empty_span(lo),
            |var| lo.ctx.object_name_span(var),
        ),
        Set::MultipleAssignments { assignments } => assignments.first().map_or_else(
            || lower_stmt_ddl::empty_span(lo),
            |assign| lo.ctx.object_name_span(&assign.name),
        ),
        Set::SetRole {
            role_name: Some(ident),
            ..
        }
        | Set::SetNames {
            charset_name: ident,
            ..
        } => lo.ctx.raw_span(ident.span),
        Set::SetSessionAuthorization(_)
        | Set::SetSessionParam(_)
        | Set::SetRole {
            role_name: None, ..
        }
        | Set::SetTimeZone { .. }
        | Set::SetNamesDefault {}
        | Set::SetTransaction { .. } => lower_stmt_ddl::empty_span(lo),
    };
    let node = lower_stmt_ddl::alloc_other_stmt(
        lo,
        init,
        NO_NAMES,
        SqlLabel(KW_SET),
        TokenLookback(8_usize),
    );
    match set {
        Set::SingleAssignment { values, .. } | Set::ParenthesizedAssignments { values, .. } => {
            lower_stmt_ddl::push_stmt_exprs(lo, node, values);
        }
        Set::MultipleAssignments { assignments } => {
            for assign in assignments.iter().rev() {
                lower_stmt_ddl::push_stmt_expr(lo, node, &assign.value);
            }
        }
        Set::SetTimeZone { value, .. } => lower_stmt_ddl::push_stmt_expr(lo, node, value),
        Set::SetSessionAuthorization(_)
        | Set::SetSessionParam(_)
        | Set::SetRole { .. }
        | Set::SetNames { .. }
        | Set::SetNamesDefault {}
        | Set::SetTransaction { .. } => {}
    }
}

/// Lower a `DECLARE` statement with all variable initializers and cursor queries.
pub(super) fn enter_declare<'a>(lo: &mut Lowerer<'a, '_, '_>, stmts: &'a [Declare]) {
    let mut init = lower_stmt_ddl::empty_span(lo);
    for ident in stmts.iter().flat_map(|decl| decl.names.iter()) {
        init = SqlLowerCtx::union_spans(init, lo.ctx.raw_span(ident.span));
    }
    let node = lower_stmt_ddl::alloc_other_stmt(
        lo,
        init,
        NO_NAMES,
        SqlLabel(STMT_KW_DECLARE),
        TokenLookback(8_usize),
    );
    for decl in stmts.iter().rev() {
        if let Some(query) = decl.for_query.as_ref() {
            lower_stmt_ddl::push_stmt_query(lo, node, query);
        }
        if let Some(assign) = decl.assignment.as_ref() {
            let expr = match assign {
                DeclareAssignment::Expr(val)
                | DeclareAssignment::Default(val)
                | DeclareAssignment::DuckAssignment(val)
                | DeclareAssignment::For(val)
                | DeclareAssignment::MsSqlAssignment(val) => val,
            };
            lower_stmt_ddl::push_stmt_expr(lo, node, expr);
        }
    }
}

/// Lower query-bearing and execution utility statements (`Copy`, `CopyIntoSnowflake`, `Directory`, `Declare`, `Cache`, `Unload`, `ExportData`).
pub(super) fn enter_data_transfer_stmt<'a>(lo: &mut Lowerer<'a, '_, '_>, stmt: &'a St) {
    if let St::Copy { source, .. } = stmt {
        match source {
            CopySource::Query(query) => {
                let node = alloc_empty_stmt(lo, SqlLabel(STMT_KW_COPY), TokenLookback(8_usize));
                lower_stmt_ddl::push_stmt_query(lo, node, query);
            }
            CopySource::Table { table_name, .. } => {
                lower_stmt_ddl::enter_named_leaf(lo, table_name, SqlLabel(STMT_KW_COPY));
            }
        }
    } else if let St::CopyIntoSnowflake {
        into,
        from_query,
        partition,
        ..
    } = stmt
    {
        let init = lo.ctx.object_name_span(into);
        let names = lo.ctx.intern_object_name(into);
        let node = lower_stmt_ddl::alloc_other_stmt(
            lo,
            init,
            names,
            SqlLabel(STMT_KW_COPY),
            TokenLookback(8_usize),
        );
        if let Some(expr) = partition.as_ref() {
            lower_stmt_ddl::push_stmt_expr(lo, node, expr);
        }
        if let Some(query) = from_query.as_ref() {
            lower_stmt_ddl::push_stmt_query(lo, node, query);
        }
    } else if let St::Directory { source, .. } = stmt {
        let node = alloc_empty_stmt(lo, SqlLabel(STMT_KW_INSERT), TokenLookback(16_usize));
        lower_stmt_ddl::push_stmt_query(lo, node, source);
    } else if let St::Declare { stmts, .. } = stmt {
        enter_declare(lo, stmts);
    } else if let St::Cache {
        table_name, query, ..
    } = stmt
    {
        let init = lo.ctx.object_name_span(table_name);
        let names = lo.ctx.intern_object_name(table_name);
        let node = lower_stmt_ddl::alloc_other_stmt(
            lo,
            init,
            names,
            SqlLabel(STMT_KW_CACHE),
            TokenLookback(8_usize),
        );
        if let Some(inner) = query.as_ref() {
            lower_stmt_ddl::push_stmt_query(lo, node, inner);
        }
    } else if let St::Unload { query, to, .. } = stmt {
        let init = lo.ctx.raw_span(to.span);
        let node = lower_stmt_ddl::alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_UNLOAD),
            TokenLookback(8_usize),
        );
        if let Some(inner) = query.as_ref() {
            lower_stmt_ddl::push_stmt_query(lo, node, inner);
        }
    } else if let St::ExportData(export) = stmt {
        let node = alloc_empty_stmt(lo, SqlLabel(STMT_KW_EXPORT), TokenLookback(16_usize));
        lower_stmt_ddl::push_stmt_query(lo, node, &export.query);
    } else {
        // Routed exclusively from `enter_other_statement`.
    }
}

/// Lower table-maintenance statements (`Analyze`, `Truncate`, `AttachDatabase`, `OptimizeTable`, `LoadData`).
pub(super) fn enter_maintenance_stmt<'a>(lo: &mut Lowerer<'a, '_, '_>, stmt: &'a St) {
    if let St::Analyze(analyze) = stmt {
        let init = analyze.table_name.as_ref().map_or_else(
            || lower_stmt_ddl::empty_span(lo),
            |obj| lo.ctx.object_name_span(obj),
        );
        let node = lower_stmt_ddl::alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_ANALYZE),
            TokenLookback(8_usize),
        );
        if let Some(parts) = analyze.partitions.as_deref() {
            lower_stmt_ddl::push_stmt_exprs(lo, node, parts);
        }
    } else if let St::Truncate(trunc) = stmt {
        let init = trunc.table_names.first().map_or_else(
            || lower_stmt_ddl::empty_span(lo),
            |tbl| lo.ctx.object_name_span(&tbl.name),
        );
        let node = lower_stmt_ddl::alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_TRUNCATE),
            TokenLookback(8_usize),
        );
        if let Some(parts) = trunc.partitions.as_deref() {
            lower_stmt_ddl::push_stmt_exprs(lo, node, parts);
        }
    } else if let St::AttachDatabase {
        schema_name,
        database_file_name,
        ..
    } = stmt
    {
        let init = lo.ctx.raw_span(schema_name.span);
        let node = lower_stmt_ddl::alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_ATTACH),
            TokenLookback(8_usize),
        );
        lower_stmt_ddl::push_stmt_expr(lo, node, database_file_name);
    } else if let St::OptimizeTable {
        name,
        predicate,
        zorder,
        ..
    } = stmt
    {
        let init = lo.ctx.object_name_span(name);
        let names = lo.ctx.intern_object_name(name);
        let node = lower_stmt_ddl::alloc_other_stmt(
            lo,
            init,
            names,
            SqlLabel(STMT_KW_OPTIMIZE),
            TokenLookback(8_usize),
        );
        if let Some(exprs) = zorder.as_deref() {
            lower_stmt_ddl::push_stmt_exprs(lo, node, exprs);
        }
        if let Some(pred) = predicate.as_ref() {
            lower_stmt_ddl::push_stmt_expr(lo, node, pred);
        }
    } else if let St::LoadData {
        table_name,
        partitioned,
        ..
    } = stmt
    {
        let init = lo.ctx.object_name_span(table_name);
        let names = lo.ctx.intern_object_name(table_name);
        let node = lower_stmt_ddl::alloc_other_stmt(
            lo,
            init,
            names,
            SqlLabel(STMT_KW_LOAD),
            TokenLookback(12_usize),
        );
        if let Some(parts) = partitioned.as_deref() {
            lower_stmt_ddl::push_stmt_exprs(lo, node, parts);
        }
    } else {
        // Routed exclusively from `enter_other_statement`.
    }
}

/// Lower execution and inspection statements (`Explain`, `ExplainTable`, `Prepare`, `Execute`, `Assert`, `Call`).
pub(super) fn enter_exec_stmt<'a>(lo: &mut Lowerer<'a, '_, '_>, stmt: &'a St) {
    if let St::Explain {
        describe_alias,
        statement,
        ..
    } = stmt
    {
        let node = alloc_empty_stmt(
            lo,
            describe_keyword(*describe_alias),
            TokenLookback(32_usize),
        );
        lower_stmt_ddl::push_child_stmt(lo, node, statement);
    } else if let St::ExplainTable {
        describe_alias,
        table_name,
        ..
    } = stmt
    {
        lower_stmt_ddl::enter_named_leaf(lo, table_name, describe_keyword(*describe_alias));
    } else if let St::Prepare {
        name, statement, ..
    } = stmt
    {
        let init = lo.ctx.raw_span(name.span);
        let node = lower_stmt_ddl::alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_PREPARE),
            TokenLookback(8_usize),
        );
        lower_stmt_ddl::push_child_stmt(lo, node, statement);
    } else if let St::Execute {
        name,
        parameters,
        using,
        ..
    } = stmt
    {
        let init = name.as_ref().map_or_else(
            || lower_stmt_ddl::empty_span(lo),
            |obj| lo.ctx.object_name_span(obj),
        );
        let node = lower_stmt_ddl::alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_EXECUTE),
            TokenLookback(8_usize),
        );
        for item in using.iter().rev() {
            lower_stmt_ddl::push_stmt_expr(lo, node, &item.expr);
        }
        lower_stmt_ddl::push_stmt_exprs(lo, node, parameters);
    } else if let St::Assert { condition, message } = stmt {
        let node = alloc_empty_stmt(lo, SqlLabel(STMT_KW_ASSERT), TokenLookback(4_usize));
        if let Some(msg) = message.as_ref() {
            lower_stmt_ddl::push_stmt_expr(lo, node, msg);
        }
        lower_stmt_ddl::push_stmt_expr(lo, node, condition);
    } else if let St::Call(func) = stmt {
        let node = alloc_empty_stmt(lo, SqlLabel(STMT_KW_CALL), TokenLookback(4_usize));
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lower_expr_other::enter_function(lo, func, Role::None);
    } else {
        // Routed exclusively from `enter_other_statement`.
    }
}
