//! Exhaustive iterative `sqlparser::ast::Statement` dismantler preventing recursive `Drop`.

use super::super::schemas;
use super::super::types::{OwnedAlterViewOp, OwnedCollateExpr, OwnedSchemaStmt};
use super::dismantle_dml;
use super::dismantle_item::DismantleItem;
use super::dismantle_type;
use sqlparser::ast::{
    AlterColumnOperation, AlterPolicyOperation, AlterView, ConditionalStatementBlock,
    ConditionalStatements, CopySource, CreateProcedureBody, CreateRuleAction, DeclareAssignment,
    FunctionDesc, MacroDefinition, RaiseStatementValue, ReturnStatementValue, ShowStatementFilter,
    ShowStatementFilterPosition, ShowStatementOptions, Statement as St, TableConstraint,
    UserDefinedTypeRepresentation,
};

/// Exhaustive pattern matching every shallow leaf `Statement` variant with no nested ASTs.
macro_rules! match_leaf_stmt {
    () => {
        St::Copy {
            source: CopySource::Table { .. },
            ..
        } | St::CreateType {
            representation: None
                | Some(
                    UserDefinedTypeRepresentation::Enum { .. }
                        | UserDefinedTypeRepresentation::Range { .. }
                        | UserDefinedTypeRepresentation::SqlDefinition { .. },
                ),
            ..
        } | St::Msck(_)
            | St::Install { .. }
            | St::Load { .. }
            | St::Open(_)
            | St::Close { .. }
            | St::CreateVirtualTable { .. }
            | St::CreateRole(_)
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
            | St::AlterTable(_)
            | St::AlterIndex { .. }
            | St::AlterType(_)
            | St::AlterCollation(_)
            | St::AlterOperator(_)
            | St::AlterOperatorFamily(_)
            | St::AlterOperatorClass(_)
            | St::AlterTextSearch(_)
            | St::AlterRole { .. }
            | St::AlterTrigger(_)
            | St::AlterConnector { .. }
            | St::AlterSession { .. }
            | St::AttachDuckDBDatabase { .. }
            | St::DetachDuckDBDatabase { .. }
            | St::Drop { .. }
            | St::DropDomain(_)
            | St::DropSecret { .. }
            | St::DropPolicy(_)
            | St::DropRule(_)
            | St::DropConnector { .. }
            | St::CreateExtension(_)
            | St::CreateCollation(_)
            | St::DropExtension(_)
            | St::DropOperator(_)
            | St::DropOperatorFamily(_)
            | St::DropOperatorClass(_)
            | St::Fetch { .. }
            | St::Flush { .. }
            | St::Discard { .. }
            | St::ShowVariable { .. }
            | St::ShowCreate { .. }
            | St::ShowProcessList { .. }
            | St::Use(_)
            | St::Comment { .. }
            | St::Commit { .. }
            | St::Rollback { .. }
            | St::CreateDatabase { .. }
            | St::DropTrigger(_)
            | St::CreateStage { .. }
            | St::CreateFileFormat { .. }
            | St::CreateWarehouse(_)
            | St::Grant(_)
            | St::GrantRole(_)
            | St::Deny(_)
            | St::Revoke(_)
            | St::RevokeRole(_)
            | St::AlterDefaultPrivileges(_)
            | St::Deallocate { .. }
            | St::Kill { .. }
            | St::ExplainTable { .. }
            | St::Savepoint { .. }
            | St::ReleaseSavepoint { .. }
            | St::UNCache { .. }
            | St::CreateSequence { .. }
            | St::Pragma { .. }
            | St::Lock(_)
            | St::LockTables { .. }
            | St::UnlockTables
            | St::LISTEN { .. }
            | St::UNLISTEN { .. }
            | St::NOTIFY { .. }
            | St::RenameTable(_)
            | St::List(_)
            | St::Put { .. }
            | St::Remove(_)
            | St::CreateUser(_)
            | St::AlterUser(_)
            | St::Vacuum(_)
            | St::Reset(_)
            | St::RefreshMaterializedView(_)
    };
}

/// Push nested statements of a `ConditionalStatements` block onto `wl`.
pub(super) fn push_cond_stmts(stmts: ConditionalStatements, wl: &mut Vec<DismantleItem>) {
    let list = match stmts {
        ConditionalStatements::Sequence { statements } => statements,
        ConditionalStatements::BeginEnd(be) => be.statements,
    };
    for stmt in list {
        wl.push(DismantleItem::Statement(Box::new(stmt)));
    }
}

/// Push condition and body statements of a `ConditionalStatementBlock` onto `wl`.
pub(super) fn push_cond_block(block: ConditionalStatementBlock, wl: &mut Vec<DismantleItem>) {
    if let Some(cond) = block.condition {
        dismantle_dml::push_expr(cond, wl);
    }
    push_cond_stmts(block.conditional_statements, wl);
}

/// Push `Where` expression inside a `ShowStatementFilter` onto `wl`.
pub(super) fn push_show_filter(filter: ShowStatementFilter, wl: &mut Vec<DismantleItem>) {
    if let ShowStatementFilter::Where(expr) = filter {
        dismantle_dml::push_expr(expr, wl);
    }
}

/// Push limit and filter expressions inside `ShowStatementOptions` onto `wl`.
pub(super) fn push_show_options(opts: ShowStatementOptions, wl: &mut Vec<DismantleItem>) {
    if let Some(lim) = opts.limit {
        dismantle_dml::push_expr(lim, wl);
    }
    if let Some(pos) = opts.filter_position {
        match pos {
            ShowStatementFilterPosition::Infix(filter)
            | ShowStatementFilterPosition::Suffix(filter) => push_show_filter(filter, wl),
        }
    }
}

/// Push `DataType` and default expressions inside a `FunctionDesc` list onto `wl`.
pub(super) fn push_func_descs(descs: Vec<FunctionDesc>, wl: &mut Vec<DismantleItem>) {
    for arg in descs.into_iter().filter_map(|desc| desc.args).flatten() {
        wl.push(DismantleItem::DataType(Box::new(arg.data_type)));
        if let Some(def) = arg.default_expr {
            dismantle_dml::push_expr(def, wl);
        }
    }
}

/// Push `Check` expressions inside a `TableConstraint` list onto `wl`.
pub(super) fn push_table_constraints(
    constraints: Vec<TableConstraint>,
    wl: &mut Vec<DismantleItem>,
) {
    for constraint in constraints {
        if let TableConstraint::Check(check) = constraint {
            wl.push(DismantleItem::Expr(check.expr));
        }
    }
}

/// Dismantle procedural control-flow statements.
pub(super) fn dismantle_procedural_stmt(stmt: St, wl: &mut Vec<DismantleItem>) {
    if let St::StartTransaction {
        statements,
        exception,
        ..
    } = stmt
    {
        for inner in statements {
            wl.push(DismantleItem::Statement(Box::new(inner)));
        }
        if let Some(handlers) = exception {
            for inner in handlers.into_iter().flat_map(|hdl| hdl.statements) {
                wl.push(DismantleItem::Statement(Box::new(inner)));
            }
        }
    } else if let St::Case(case_stmt) = stmt {
        if let Some(expr) = case_stmt.match_expr {
            dismantle_dml::push_expr(expr, wl);
        }
        for block in case_stmt.when_blocks {
            push_cond_block(block, wl);
        }
        if let Some(block) = case_stmt.else_block {
            push_cond_block(block, wl);
        }
    } else if let St::If(if_stmt) = stmt {
        push_cond_block(if_stmt.if_block, wl);
        for block in if_stmt.elseif_blocks {
            push_cond_block(block, wl);
        }
        if let Some(block) = if_stmt.else_block {
            push_cond_block(block, wl);
        }
    } else if let St::While(whl) = stmt {
        push_cond_block(whl.while_block, wl);
    } else if let St::Raise(raise) = stmt {
        if let Some(RaiseStatementValue::UsingMessage(expr) | RaiseStatementValue::Expr(expr)) =
            raise.value
        {
            dismantle_dml::push_expr(expr, wl);
        }
    } else if let St::RaisError {
        message,
        severity,
        state,
        arguments,
        ..
    } = stmt
    {
        wl.push(DismantleItem::Expr(message));
        wl.push(DismantleItem::Expr(severity));
        wl.push(DismantleItem::Expr(state));
        dismantle_dml::push_exprs(arguments, wl);
    } else if let St::Throw(throw_stmt) = stmt {
        if let Some(expr) = throw_stmt.error_number {
            wl.push(DismantleItem::Expr(expr));
        }
        if let Some(expr) = throw_stmt.message {
            wl.push(DismantleItem::Expr(expr));
        }
        if let Some(expr) = throw_stmt.state {
            wl.push(DismantleItem::Expr(expr));
        }
    } else if let St::Print(print_stmt) = stmt {
        wl.push(DismantleItem::Expr(print_stmt.message));
    } else if let St::WaitFor(wait_stmt) = stmt {
        dismantle_dml::push_expr(wait_stmt.expr, wl);
    } else if let St::Return(ret) = stmt {
        if let Some(ReturnStatementValue::Expr(expr)) = ret.value {
            dismantle_dml::push_expr(expr, wl);
        }
    } else {
        // Routed exclusively from matching arms in `dismantle_statement`.
    }
}

/// Dismantle DDL statements (`CreateTable`, `CreateForeignTable`, `CreateDomain`, `CreateType`, `CreateMacro`, `CreateProcedure`).
pub(super) fn dismantle_ddl_stmt(stmt: St, wl: &mut Vec<DismantleItem>) {
    if let St::CreateTable(table) = stmt {
        if let Some(query) = table.query {
            wl.push(DismantleItem::Query(query));
        }
        for col in table.columns {
            dismantle_type::dismantle_column_def(col, wl);
        }
        push_table_constraints(table.constraints, wl);
    } else if let St::CreateForeignTable(table) = stmt {
        for col in table.columns {
            dismantle_type::dismantle_column_def(col, wl);
        }
        push_table_constraints(table.constraints, wl);
    } else if let St::CreateDomain(dom) = stmt {
        wl.push(DismantleItem::DataType(Box::new(dom.data_type)));
        if let Some(def) = dom.default {
            dismantle_dml::push_expr(def, wl);
        }
        push_table_constraints(dom.constraints, wl);
    } else if let St::CreateType {
        representation: Some(UserDefinedTypeRepresentation::Composite { attributes }),
        ..
    } = stmt
    {
        for attr in attributes {
            wl.push(DismantleItem::DataType(Box::new(attr.data_type)));
        }
    } else if let St::CreateMacro {
        args, definition, ..
    } = stmt
    {
        for def in args
            .into_iter()
            .flatten()
            .filter_map(|arg| arg.default_expr)
        {
            dismantle_dml::push_expr(def, wl);
        }
        match definition {
            MacroDefinition::Expr(expr) => dismantle_dml::push_expr(expr, wl),
            MacroDefinition::Table(query) => wl.push(DismantleItem::Query(query)),
        }
    } else if let St::CreateProcedure { params, body, .. } = stmt {
        for param in params.into_iter().flatten() {
            wl.push(DismantleItem::DataType(Box::new(param.data_type)));
            if let Some(def) = param.default {
                dismantle_dml::push_expr(def, wl);
            }
        }
        match body {
            CreateProcedureBody::As(stmts) => push_cond_stmts(stmts, wl),
            CreateProcedureBody::BeginAtomic(be) => {
                for inner in be.statements {
                    wl.push(DismantleItem::Statement(Box::new(inner)));
                }
            }
        }
    } else {
        // Routed exclusively from matching arms in `dismantle_statement`.
    }
}

/// Dismantle `CreateRule`, `CreatePolicy`, `AlterPolicy`, `CreateTrigger`, and `CreateIndex`.
pub(super) fn dismantle_ddl_rules_and_index(stmt: St, wl: &mut Vec<DismantleItem>) {
    if let St::CreateRule(rule) = stmt {
        if let Some(cond) = rule.condition {
            dismantle_dml::push_expr(cond, wl);
        }
        match rule.action {
            CreateRuleAction::Nothing => {}
            CreateRuleAction::Statement(inner) => wl.push(DismantleItem::Statement(inner)),
            CreateRuleAction::Statements(list) => {
                for inner in list {
                    wl.push(DismantleItem::Statement(Box::new(inner)));
                }
            }
        }
    } else if let St::CreatePolicy(pol) = stmt {
        if let Some(expr) = pol.using {
            dismantle_dml::push_expr(expr, wl);
        }
        if let Some(expr) = pol.with_check {
            dismantle_dml::push_expr(expr, wl);
        }
    } else if let St::AlterPolicy(pol) = stmt {
        if let AlterPolicyOperation::Apply {
            using, with_check, ..
        } = pol.operation
        {
            if let Some(expr) = using {
                dismantle_dml::push_expr(expr, wl);
            }
            if let Some(expr) = with_check {
                dismantle_dml::push_expr(expr, wl);
            }
        }
    } else if let St::CreateTrigger(trig) = stmt {
        if let Some(cond) = trig.condition {
            dismantle_dml::push_expr(cond, wl);
        }
        if let Some(stmts) = trig.statements {
            push_cond_stmts(stmts, wl);
        }
    } else if let St::CreateIndex(idx) = stmt {
        for col in idx.columns {
            wl.push(DismantleItem::OrderByExpr(Box::new(col.column)));
        }
        dismantle_dml::push_exprs(idx.with, wl);
        if let Some(pred) = idx.predicate {
            dismantle_dml::push_expr(pred, wl);
        }
    } else {
        // Routed exclusively from matching arms in `dismantle_statement`.
    }
}

/// Dismantle `Declare`, `CopyIntoSnowflake`, `Cache`, `Unload`, `ExportData`, `Assert`, and `Execute`.
pub(super) fn dismantle_utility_stmt(stmt: St, wl: &mut Vec<DismantleItem>) {
    if let St::Declare { stmts, .. } = stmt {
        for decl in stmts {
            if let Some(dt) = decl.data_type {
                wl.push(DismantleItem::DataType(Box::new(dt)));
            }
            if let Some(assign) = decl.assignment {
                let expr = match assign {
                    DeclareAssignment::Expr(val)
                    | DeclareAssignment::Default(val)
                    | DeclareAssignment::DuckAssignment(val)
                    | DeclareAssignment::For(val)
                    | DeclareAssignment::MsSqlAssignment(val) => val,
                };
                wl.push(DismantleItem::Expr(expr));
            }
            if let Some(query) = decl.for_query {
                wl.push(DismantleItem::Query(query));
            }
        }
    } else if let St::CopyIntoSnowflake {
        from_query,
        partition,
        ..
    } = stmt
    {
        if let Some(query) = from_query {
            wl.push(DismantleItem::Query(query));
        }
        if let Some(expr) = partition {
            wl.push(DismantleItem::Expr(expr));
        }
    } else if let St::Cache { query, options, .. }
    | St::Unload {
        query,
        with: options,
        ..
    } = stmt
    {
        if let Some(inner_query) = query {
            wl.push(DismantleItem::Query(inner_query));
        }
        for opt in options {
            dismantle_type::dismantle_sql_option(opt, wl);
        }
    } else if let St::ExportData(export) = stmt {
        for opt in export.options {
            dismantle_type::dismantle_sql_option(opt, wl);
        }
        wl.push(DismantleItem::Query(export.query));
    } else if let St::Assert { condition, message } = stmt {
        dismantle_dml::push_expr(condition, wl);
        if let Some(msg) = message {
            dismantle_dml::push_expr(msg, wl);
        }
    } else if let St::Execute {
        parameters, using, ..
    } = stmt
    {
        dismantle_dml::push_exprs(parameters, wl);
        for item in using {
            dismantle_dml::push_expr(item.expr, wl);
        }
    } else {
        // Routed exclusively from matching arms in `dismantle_statement`.
    }
}

/// Dismantle `Analyze`, `Truncate`, `AttachDatabase`, `OptimizeTable`, and `LoadData`.
pub(super) fn dismantle_maint_stmt(stmt: St, wl: &mut Vec<DismantleItem>) {
    if let St::Analyze(analyze) = stmt {
        if let Some(parts) = analyze.partitions {
            dismantle_dml::push_exprs(parts, wl);
        }
    } else if let St::Truncate(trunc) = stmt {
        if let Some(parts) = trunc.partitions {
            dismantle_dml::push_exprs(parts, wl);
        }
    } else if let St::AttachDatabase {
        database_file_name, ..
    } = stmt
    {
        dismantle_dml::push_expr(database_file_name, wl);
    } else if let St::OptimizeTable {
        predicate, zorder, ..
    } = stmt
    {
        if let Some(pred) = predicate {
            dismantle_dml::push_expr(pred, wl);
        }
        if let Some(exprs) = zorder {
            dismantle_dml::push_exprs(exprs, wl);
        }
    } else if let St::LoadData {
        partitioned: Some(parts),
        ..
    } = stmt
    {
        dismantle_dml::push_exprs(parts, wl);
    } else {
        // Routed exclusively from matching arms in `dismantle_statement`.
    }
}

/// Dismantle an `AlterView` statement's replacement query, column default, and options.
pub(super) fn dismantle_alter_view(view: AlterView, wl: &mut Vec<DismantleItem>) {
    match schemas::take_alter_view_op(view.operation) {
        OwnedAlterViewOp::As {
            query,
            with_options,
        } => {
            dismantle_type::dismantle_sql_options(with_options, wl);
            wl.push(DismantleItem::Query(query));
        }
        OwnedAlterViewOp::AlterColumn(op) => match *op {
            AlterColumnOperation::SetDefault { value } => dismantle_dml::push_expr(value, wl),
            AlterColumnOperation::SetDataType {
                data_type, using, ..
            } => {
                wl.push(DismantleItem::DataType(Box::new(data_type)));
                if let Some(expr) = using {
                    dismantle_dml::push_expr(expr, wl);
                }
            }
            AlterColumnOperation::SetNotNull
            | AlterColumnOperation::DropNotNull
            | AlterColumnOperation::DropDefault
            | AlterColumnOperation::AddGenerated { .. }
            | AlterColumnOperation::GenericOptions { .. } => {}
        },
        OwnedAlterViewOp::SetOptions(options) => {
            dismantle_type::dismantle_sql_options(options, wl);
        }
        OwnedAlterViewOp::Noop => {}
    }
}

/// Exhaustively push nested AST children of one `Statement` onto `wl`.
pub(super) fn dismantle_statement(stmt: St, wl: &mut Vec<DismantleItem>) {
    match stmt {
        St::Query(query)
        | St::Directory { source: query, .. }
        | St::Copy {
            source: CopySource::Query(query),
            ..
        } => wl.push(DismantleItem::Query(query)),
        St::CreateView(view) => wl.push(DismantleItem::Query(view.query)),
        St::AlterView(view) => dismantle_alter_view(view, wl),
        St::Insert(insert) => dismantle_dml::dismantle_insert(insert, wl),
        St::Update(update) => dismantle_dml::dismantle_update(update, wl),
        St::Delete(delete) => dismantle_dml::dismantle_delete(delete, wl),
        St::Merge(merge) => dismantle_dml::dismantle_merge(merge, wl),
        St::Set(set) => dismantle_dml::dismantle_set(set, wl),
        St::Call(func) => wl.push(DismantleItem::Function(Box::new(func))),
        St::CreateFunction(func) => dismantle_dml::dismantle_create_function(func, wl),
        St::Explain { statement, .. } => wl.push(DismantleItem::Statement(statement)),
        St::Prepare {
            data_types,
            statement,
            ..
        } => {
            for dt in data_types {
                wl.push(DismantleItem::DataType(Box::new(dt)));
            }
            wl.push(DismantleItem::Statement(statement));
        }
        St::DropFunction(df) => push_func_descs(df.func_desc, wl),
        St::DropProcedure { proc_desc, .. } => push_func_descs(proc_desc, wl),
        St::AlterFunction(af) => push_func_descs(vec![af.function], wl),
        St::ShowFunctions { filter }
        | St::ShowStatus { filter, .. }
        | St::ShowVariables { filter, .. }
        | St::ShowCollation { filter } => {
            if let Some(filt) = filter {
                push_show_filter(filt, wl);
            }
        }
        St::ShowCharset(sc) => {
            if let Some(filt) = sc.filter {
                push_show_filter(filt, wl);
            }
        }
        St::ShowColumns { show_options, .. }
        | St::ShowCatalogs { show_options, .. }
        | St::ShowDatabases { show_options, .. }
        | St::ShowSchemas { show_options, .. }
        | St::ShowTables { show_options, .. }
        | St::ShowViews { show_options, .. } => push_show_options(show_options, wl),
        St::ShowObjects(so) => push_show_options(so.show_options, wl),
        St::StartTransaction { .. }
        | St::Case(_)
        | St::If(_)
        | St::While(_)
        | St::Raise(_)
        | St::RaisError { .. }
        | St::Throw(_)
        | St::Print(_)
        | St::WaitFor(_)
        | St::Return(_) => {
            dismantle_procedural_stmt(stmt, wl);
        }
        St::CreateTable(_)
        | St::CreateForeignTable(_)
        | St::CreateDomain(_)
        | St::CreateType {
            representation: Some(UserDefinedTypeRepresentation::Composite { .. }),
            ..
        }
        | St::CreateMacro { .. }
        | St::CreateProcedure { .. } => dismantle_ddl_stmt(stmt, wl),
        St::CreateRule(_)
        | St::CreatePolicy(_)
        | St::AlterPolicy(_)
        | St::CreateTrigger(_)
        | St::CreateIndex(_) => dismantle_ddl_rules_and_index(stmt, wl),
        St::Declare { .. }
        | St::CopyIntoSnowflake { .. }
        | St::Cache { .. }
        | St::Unload { .. }
        | St::ExportData(_)
        | St::Assert { .. }
        | St::Execute { .. } => {
            dismantle_utility_stmt(stmt, wl);
        }
        St::Analyze(_)
        | St::Truncate(_)
        | St::AttachDatabase { .. }
        | St::OptimizeTable { .. }
        | St::LoadData { .. } => dismantle_maint_stmt(stmt, wl),
        match_leaf_stmt!() => {}
        other @ match_schema_stmt_variants!() => match schemas::take_schema_stmt(other) {
            OwnedSchemaStmt::Create {
                options,
                default_collate_spec,
            } => {
                dismantle_type::dismantle_sql_options(options, wl);
                if let OwnedCollateExpr::Present(expr) = default_collate_spec {
                    dismantle_dml::push_expr(*expr, wl);
                }
            }
            OwnedSchemaStmt::Leaf => {}
        },
    }
}
