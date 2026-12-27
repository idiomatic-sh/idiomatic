//! Exhaustive iterative `sqlparser::ast::Statement` dismantler preventing recursive `Drop`.

use super::dismantle::DismantleItem;
use super::dismantle_dml::{
    dismantle_create_function, dismantle_delete, dismantle_insert, dismantle_merge, dismantle_set,
    dismantle_update, push_expr, push_exprs,
};
use super::dismantle_type::{dismantle_column_def, dismantle_sql_option, dismantle_sql_options};
use sqlparser::ast::{
    AlterColumnOperation, AlterPolicyOperation, AlterViewOperation, ConditionalStatementBlock,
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
            | St::AlterSchema(_)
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

/// Borrowed worklist wrapper for iterative `Statement` dismantling helpers.
struct StmtDismantler<'a>(&'a mut Vec<DismantleItem>);

impl StmtDismantler<'_> {
    /// Push nested statements of a `ConditionalStatements` block onto `self.0`.
    fn push_cond_stmts(&mut self, stmts: ConditionalStatements) {
        let list = match stmts {
            ConditionalStatements::Sequence { statements } => statements,
            ConditionalStatements::BeginEnd(be) => be.statements,
        };
        for stmt in list {
            self.0.push(DismantleItem::Statement(Box::new(stmt)));
        }
    }

    /// Push condition and body statements of a `ConditionalStatementBlock` onto `self.0`.
    fn push_cond_block(&mut self, block: ConditionalStatementBlock) {
        if let Some(cond) = block.condition {
            push_expr(cond, self.0);
        }
        let list = match block.conditional_statements {
            ConditionalStatements::Sequence { statements } => statements,
            ConditionalStatements::BeginEnd(be) => be.statements,
        };
        for stmt in list {
            self.0.push(DismantleItem::Statement(Box::new(stmt)));
        }
    }

    /// Push `Where` expression inside a `ShowStatementFilter` onto `self.0`.
    fn push_show_filter(&mut self, filter: ShowStatementFilter) {
        if let ShowStatementFilter::Where(expr) = filter {
            push_expr(expr, self.0);
        }
    }

    /// Push limit and filter expressions inside `ShowStatementOptions` onto `self.0`.
    fn push_show_options(&mut self, opts: ShowStatementOptions) {
        if let Some(lim) = opts.limit {
            push_expr(lim, self.0);
        }
        if let Some(pos) = opts.filter_position {
            match pos {
                ShowStatementFilterPosition::Infix(filter)
                | ShowStatementFilterPosition::Suffix(filter) => self.push_show_filter(filter),
            }
        }
    }

    /// Push `DataType` and default expressions inside a `FunctionDesc` list onto `self.0`.
    fn push_func_descs(&mut self, descs: Vec<FunctionDesc>) {
        for arg in descs.into_iter().filter_map(|desc| desc.args).flatten() {
            self.0
                .push(DismantleItem::DataType(Box::new(arg.data_type)));
            if let Some(def) = arg.default_expr {
                push_expr(def, self.0);
            }
        }
    }

    /// Push `Check` expressions inside a `TableConstraint` list onto `self.0`.
    fn push_table_constraints(&mut self, constraints: Vec<TableConstraint>) {
        for constraint in constraints {
            if let TableConstraint::Check(check) = constraint {
                self.0.push(DismantleItem::Expr(check.expr));
            }
        }
    }

    /// Dismantle procedural control-flow statements (`StartTransaction`, `Case`, `If`, `While`, `Raise`, `RaisError`, `Throw`, `Print`, `WaitFor`, `Return`).
    fn dismantle_procedural_stmt(&mut self, stmt: St) {
        if let St::StartTransaction {
            statements,
            exception,
            ..
        } = stmt
        {
            for inner in statements {
                self.0.push(DismantleItem::Statement(Box::new(inner)));
            }
            if let Some(handlers) = exception {
                for inner in handlers.into_iter().flat_map(|hdl| hdl.statements) {
                    self.0.push(DismantleItem::Statement(Box::new(inner)));
                }
            }
        } else if let St::Case(case_stmt) = stmt {
            if let Some(expr) = case_stmt.match_expr {
                push_expr(expr, self.0);
            }
            for block in case_stmt.when_blocks {
                self.push_cond_block(block);
            }
            if let Some(block) = case_stmt.else_block {
                self.push_cond_block(block);
            }
        } else if let St::If(if_stmt) = stmt {
            self.push_cond_block(if_stmt.if_block);
            for block in if_stmt.elseif_blocks {
                self.push_cond_block(block);
            }
            if let Some(block) = if_stmt.else_block {
                self.push_cond_block(block);
            }
        } else if let St::While(whl) = stmt {
            self.push_cond_block(whl.while_block);
        } else if let St::Raise(raise) = stmt {
            if let Some(RaiseStatementValue::UsingMessage(expr) | RaiseStatementValue::Expr(expr)) =
                raise.value
            {
                push_expr(expr, self.0);
            }
        } else if let St::RaisError {
            message,
            severity,
            state,
            arguments,
            ..
        } = stmt
        {
            self.0.push(DismantleItem::Expr(message));
            self.0.push(DismantleItem::Expr(severity));
            self.0.push(DismantleItem::Expr(state));
            push_exprs(arguments, self.0);
        } else if let St::Throw(throw_stmt) = stmt {
            if let Some(expr) = throw_stmt.error_number {
                self.0.push(DismantleItem::Expr(expr));
            }
            if let Some(expr) = throw_stmt.message {
                self.0.push(DismantleItem::Expr(expr));
            }
            if let Some(expr) = throw_stmt.state {
                self.0.push(DismantleItem::Expr(expr));
            }
        } else if let St::Print(print_stmt) = stmt {
            self.0.push(DismantleItem::Expr(print_stmt.message));
        } else if let St::WaitFor(wait_stmt) = stmt {
            push_expr(wait_stmt.expr, self.0);
        } else if let St::Return(ret) = stmt {
            if let Some(ReturnStatementValue::Expr(expr)) = ret.value {
                push_expr(expr, self.0);
            }
        } else {
            // Routed exclusively from matching arms in `dismantle_statement`.
        }
    }

    /// Dismantle DDL statements (`CreateTable`, `CreateForeignTable`, `CreateDomain`, `CreateType`, `CreateMacro`, `CreateProcedure`).
    fn dismantle_ddl_stmt(&mut self, stmt: St) {
        if let St::CreateTable(table) = stmt {
            if let Some(query) = table.query {
                self.0.push(DismantleItem::Query(query));
            }
            for col in table.columns {
                dismantle_column_def(col, self.0);
            }
            self.push_table_constraints(table.constraints);
        } else if let St::CreateForeignTable(table) = stmt {
            for col in table.columns {
                dismantle_column_def(col, self.0);
            }
            self.push_table_constraints(table.constraints);
        } else if let St::CreateDomain(dom) = stmt {
            self.0
                .push(DismantleItem::DataType(Box::new(dom.data_type)));
            if let Some(def) = dom.default {
                push_expr(def, self.0);
            }
            self.push_table_constraints(dom.constraints);
        } else if let St::CreateType {
            representation: Some(UserDefinedTypeRepresentation::Composite { attributes }),
            ..
        } = stmt
        {
            for attr in attributes {
                self.0
                    .push(DismantleItem::DataType(Box::new(attr.data_type)));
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
                push_expr(def, self.0);
            }
            match definition {
                MacroDefinition::Expr(expr) => push_expr(expr, self.0),
                MacroDefinition::Table(query) => self.0.push(DismantleItem::Query(query)),
            }
        } else if let St::CreateProcedure { params, body, .. } = stmt {
            for param in params.into_iter().flatten() {
                self.0
                    .push(DismantleItem::DataType(Box::new(param.data_type)));
                if let Some(def) = param.default {
                    push_expr(def, self.0);
                }
            }
            match body {
                CreateProcedureBody::As(stmts) => self.push_cond_stmts(stmts),
                CreateProcedureBody::BeginAtomic(be) => {
                    for inner in be.statements {
                        self.0.push(DismantleItem::Statement(Box::new(inner)));
                    }
                }
            }
        } else {
            // Routed exclusively from matching arms in `dismantle_statement`.
        }
    }

    /// Dismantle `CreateRule`, `CreatePolicy`, `AlterPolicy`, `CreateTrigger`, `CreateIndex`, and `CreateSchema`.
    fn dismantle_ddl_rules_and_schema(&mut self, stmt: St) {
        if let St::CreateRule(rule) = stmt {
            if let Some(cond) = rule.condition {
                push_expr(cond, self.0);
            }
            match rule.action {
                CreateRuleAction::Nothing => {}
                CreateRuleAction::Statement(inner) => self.0.push(DismantleItem::Statement(inner)),
                CreateRuleAction::Statements(list) => {
                    for inner in list {
                        self.0.push(DismantleItem::Statement(Box::new(inner)));
                    }
                }
            }
        } else if let St::CreatePolicy(pol) = stmt {
            if let Some(expr) = pol.using {
                push_expr(expr, self.0);
            }
            if let Some(expr) = pol.with_check {
                push_expr(expr, self.0);
            }
        } else if let St::AlterPolicy(pol) = stmt {
            if let AlterPolicyOperation::Apply {
                using, with_check, ..
            } = pol.operation
            {
                if let Some(expr) = using {
                    push_expr(expr, self.0);
                }
                if let Some(expr) = with_check {
                    push_expr(expr, self.0);
                }
            }
        } else if let St::CreateTrigger(trig) = stmt {
            if let Some(cond) = trig.condition {
                push_expr(cond, self.0);
            }
            if let Some(stmts) = trig.statements {
                self.push_cond_stmts(stmts);
            }
        } else if let St::CreateIndex(idx) = stmt {
            for col in idx.columns {
                self.0
                    .push(DismantleItem::OrderByExpr(Box::new(col.column)));
            }
            push_exprs(idx.with, self.0);
            if let Some(pred) = idx.predicate {
                push_expr(pred, self.0);
            }
        } else if let St::CreateSchema {
            with,
            options,
            default_collate_spec,
            ..
        } = stmt
        {
            for opt in with
                .into_iter()
                .flatten()
                .chain(options.into_iter().flatten())
            {
                dismantle_sql_option(opt, self.0);
            }
            if let Some(expr) = default_collate_spec {
                push_expr(expr, self.0);
            }
        } else {
            // Routed exclusively from matching arms in `dismantle_statement`.
        }
    }

    /// Dismantle `Declare`, `CopyIntoSnowflake`, `Cache`, `Unload`, `ExportData`, `Assert`, and `Execute`.
    fn dismantle_utility_stmt(&mut self, stmt: St) {
        if let St::Declare { stmts, .. } = stmt {
            for decl in stmts {
                if let Some(dt) = decl.data_type {
                    self.0.push(DismantleItem::DataType(Box::new(dt)));
                }
                if let Some(assign) = decl.assignment {
                    let expr = match assign {
                        DeclareAssignment::Expr(val)
                        | DeclareAssignment::Default(val)
                        | DeclareAssignment::DuckAssignment(val)
                        | DeclareAssignment::For(val)
                        | DeclareAssignment::MsSqlAssignment(val) => val,
                    };
                    self.0.push(DismantleItem::Expr(expr));
                }
                if let Some(query) = decl.for_query {
                    self.0.push(DismantleItem::Query(query));
                }
            }
        } else if let St::CopyIntoSnowflake {
            from_query,
            partition,
            ..
        } = stmt
        {
            if let Some(query) = from_query {
                self.0.push(DismantleItem::Query(query));
            }
            if let Some(expr) = partition {
                self.0.push(DismantleItem::Expr(expr));
            }
        } else if let St::Cache { query, options, .. }
        | St::Unload {
            query,
            with: options,
            ..
        } = stmt
        {
            if let Some(inner_query) = query {
                self.0.push(DismantleItem::Query(inner_query));
            }
            for opt in options {
                dismantle_sql_option(opt, self.0);
            }
        } else if let St::ExportData(export) = stmt {
            for opt in export.options {
                dismantle_sql_option(opt, self.0);
            }
            self.0.push(DismantleItem::Query(export.query));
        } else if let St::Assert { condition, message } = stmt {
            push_expr(condition, self.0);
            if let Some(msg) = message {
                push_expr(msg, self.0);
            }
        } else if let St::Execute {
            parameters, using, ..
        } = stmt
        {
            push_exprs(parameters, self.0);
            for item in using {
                push_expr(item.expr, self.0);
            }
        } else {
            // Routed exclusively from matching arms in `dismantle_statement`.
        }
    }

    /// Dismantle `Analyze`, `Truncate`, `AttachDatabase`, `OptimizeTable`, and `LoadData`.
    fn dismantle_maint_stmt(&mut self, stmt: St) {
        if let St::Analyze(analyze) = stmt {
            if let Some(parts) = analyze.partitions {
                push_exprs(parts, self.0);
            }
        } else if let St::Truncate(trunc) = stmt {
            if let Some(parts) = trunc.partitions {
                push_exprs(parts, self.0);
            }
        } else if let St::AttachDatabase {
            database_file_name, ..
        } = stmt
        {
            push_expr(database_file_name, self.0);
        } else if let St::OptimizeTable {
            predicate, zorder, ..
        } = stmt
        {
            if let Some(pred) = predicate {
                push_expr(pred, self.0);
            }
            if let Some(exprs) = zorder {
                push_exprs(exprs, self.0);
            }
        } else if let St::LoadData {
            partitioned: Some(parts),
            ..
        } = stmt
        {
            push_exprs(parts, self.0);
        } else {
            // Routed exclusively from matching arms in `dismantle_statement`.
        }
    }
    /// Dismantle an `AlterView` statement's replacement query, column default, and options.
    fn dismantle_alter_view(&mut self, view: sqlparser::ast::AlterView) {
        match view.operation {
            AlterViewOperation::As {
                query,
                with_options,
                ..
            } => {
                dismantle_sql_options(with_options, self.0);
                self.0.push(DismantleItem::Query(query));
            }
            AlterViewOperation::AlterColumn { op, .. } => match op {
                AlterColumnOperation::SetDefault { value } => push_expr(value, self.0),
                AlterColumnOperation::SetDataType {
                    data_type, using, ..
                } => {
                    self.0.push(DismantleItem::DataType(Box::new(data_type)));
                    if let Some(expr) = using {
                        push_expr(expr, self.0);
                    }
                }
                AlterColumnOperation::SetNotNull
                | AlterColumnOperation::DropNotNull
                | AlterColumnOperation::DropDefault
                | AlterColumnOperation::AddGenerated { .. }
                | AlterColumnOperation::GenericOptions { .. } => {}
            },
            AlterViewOperation::SetOptions { options } => {
                dismantle_sql_options(options, self.0);
            }
            AlterViewOperation::OwnerTo(_)
            | AlterViewOperation::RenameColumn { .. }
            | AlterViewOperation::RenameTo { .. }
            | AlterViewOperation::SetSchema { .. }
            | AlterViewOperation::ResetOptions { .. } => {}
        }
    }
}

/// Exhaustively push nested AST children of one `Statement` onto `wl`.
pub(super) fn dismantle_statement(stmt: St, wl: &mut Vec<DismantleItem>) {
    let mut dismantler = StmtDismantler(wl);
    match stmt {
        St::Query(query)
        | St::Directory { source: query, .. }
        | St::Copy {
            source: CopySource::Query(query),
            ..
        } => dismantler.0.push(DismantleItem::Query(query)),
        St::CreateView(view) => dismantler.0.push(DismantleItem::Query(view.query)),
        St::AlterView(view) => dismantler.dismantle_alter_view(view),
        St::Insert(insert) => dismantle_insert(insert, dismantler.0),
        St::Update(update) => dismantle_update(update, dismantler.0),
        St::Delete(delete) => dismantle_delete(delete, dismantler.0),
        St::Merge(merge) => dismantle_merge(merge, dismantler.0),
        St::Set(set) => dismantle_set(set, dismantler.0),
        St::Call(func) => dismantler.0.push(DismantleItem::Function(Box::new(func))),
        St::CreateFunction(func) => dismantle_create_function(func, dismantler.0),
        St::Explain { statement, .. } => dismantler.0.push(DismantleItem::Statement(statement)),
        St::Prepare {
            data_types,
            statement,
            ..
        } => {
            for dt in data_types {
                dismantler.0.push(DismantleItem::DataType(Box::new(dt)));
            }
            dismantler.0.push(DismantleItem::Statement(statement));
        }
        St::DropFunction(df) => dismantler.push_func_descs(df.func_desc),
        St::DropProcedure { proc_desc, .. } => dismantler.push_func_descs(proc_desc),
        St::AlterFunction(af) => dismantler.push_func_descs(vec![af.function]),
        St::ShowFunctions { filter }
        | St::ShowStatus { filter, .. }
        | St::ShowVariables { filter, .. }
        | St::ShowCollation { filter } => {
            if let Some(filt) = filter {
                dismantler.push_show_filter(filt);
            }
        }
        St::ShowCharset(sc) => {
            if let Some(filt) = sc.filter {
                dismantler.push_show_filter(filt);
            }
        }
        St::ShowColumns { show_options, .. }
        | St::ShowCatalogs { show_options, .. }
        | St::ShowDatabases { show_options, .. }
        | St::ShowSchemas { show_options, .. }
        | St::ShowTables { show_options, .. }
        | St::ShowViews { show_options, .. } => dismantler.push_show_options(show_options),
        St::ShowObjects(so) => dismantler.push_show_options(so.show_options),
        St::StartTransaction { .. }
        | St::Case(_)
        | St::If(_)
        | St::While(_)
        | St::Raise(_)
        | St::RaisError { .. }
        | St::Throw(_)
        | St::Print(_)
        | St::WaitFor(_)
        | St::Return(_) => dismantler.dismantle_procedural_stmt(stmt),
        St::CreateTable(_)
        | St::CreateForeignTable(_)
        | St::CreateDomain(_)
        | St::CreateType {
            representation: Some(UserDefinedTypeRepresentation::Composite { .. }),
            ..
        }
        | St::CreateMacro { .. }
        | St::CreateProcedure { .. } => dismantler.dismantle_ddl_stmt(stmt),
        St::CreateRule(_)
        | St::CreatePolicy(_)
        | St::AlterPolicy(_)
        | St::CreateTrigger(_)
        | St::CreateIndex(_)
        | St::CreateSchema { .. } => dismantler.dismantle_ddl_rules_and_schema(stmt),
        St::Declare { .. }
        | St::CopyIntoSnowflake { .. }
        | St::Cache { .. }
        | St::Unload { .. }
        | St::ExportData(_)
        | St::Assert { .. }
        | St::Execute { .. } => dismantler.dismantle_utility_stmt(stmt),
        St::Analyze(_)
        | St::Truncate(_)
        | St::AttachDatabase { .. }
        | St::OptimizeTable { .. }
        | St::LoadData { .. } => dismantler.dismantle_maint_stmt(stmt),
        match_leaf_stmt!() => {}
    }
}
