//! Exhaustive iterative lowering of non-primary SQL `Statement` variants with real spans.
//!
//! Eliminates childless zero-span `OtherStmt` fabrication by lowering every child `Statement`,
//! `Query`, `TableFactor`, `Function`, `SelectItem`, and `Expr` across all `sqlparser::ast::Statement`
//! variants and anchoring every statement node to real source token spans.

use super::super::types::{SqlLabel, TokenLookback};
use super::builder::LowerCtx;
use super::lower_driver::{LowerStep, Lowerer};
use super::lower_expr_other::ExprOtherLower;
use super::lower_from::FromStep;
use super::lower_query::QueryStep;
use super::lower_stmt_ddl::{DdlLower, NO_NAMES, ShowFilterRef};
use super::lower_stmt_leaves::StmtLeafLower;
use crate::domain::fields::types::Role;
use sqlparser::ast::{
    CopySource, DeclareAssignment, DescribeAlias, Merge, MergeAction, MergeClause, MergeInsertKind,
    MergeUpdateKind, OutputClause, Set, Statement as St,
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
        St::AlterSchema(_)
            | St::AlterFunction(_)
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
        DescribeAlias::Explain => SqlLabel("EXPLAIN"),
        DescribeAlias::Describe => SqlLabel("DESCRIBE"),
        DescribeAlias::Desc => SqlLabel("DESC"),
    }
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
        | St::Call(_) => OtherStmtLower(lo).enter_exec_stmt(stmt),
        St::Merge(merge) => OtherStmtLower(lo).enter_merge(merge),
        St::Set(set) => OtherStmtLower(lo).enter_set(set),
        St::CreateFunction(func) => DdlLower(lo).enter_create_function(func),
        St::AlterView(view) => DdlLower(lo).enter_alter_view(view),
        St::Copy { .. }
        | St::CopyIntoSnowflake { .. }
        | St::Directory { .. }
        | St::Declare { .. }
        | St::Cache { .. }
        | St::Unload { .. }
        | St::ExportData(_) => OtherStmtLower(lo).enter_data_transfer_stmt(stmt),
        St::Analyze(_)
        | St::Truncate(_)
        | St::AttachDatabase { .. }
        | St::OptimizeTable { .. }
        | St::LoadData { .. } => OtherStmtLower(lo).enter_maintenance_stmt(stmt),
        St::Case(_) | St::If(_) | St::While(_) | St::StartTransaction { .. } => {
            DdlLower(lo).enter_control_blocks(stmt);
        }
        St::Raise(_)
        | St::RaisError { .. }
        | St::Throw(_)
        | St::Print(_)
        | St::WaitFor(_)
        | St::Return(_) => DdlLower(lo).enter_control_exprs(stmt),
        St::CreateProcedure { .. }
        | St::CreateMacro { .. }
        | St::CreateRule(_)
        | St::CreatePolicy(_)
        | St::AlterPolicy(_) => DdlLower(lo).enter_ddl_routines(stmt),
        St::CreateTrigger(_)
        | St::CreateIndex(_)
        | St::CreateSchema { .. }
        | St::CreateDomain(_) => DdlLower(lo).enter_ddl_objects(stmt),
        St::ShowFunctions { filter }
        | St::ShowStatus { filter, .. }
        | St::ShowVariables { filter, .. }
        | St::ShowCollation { filter } => {
            let fref = filter
                .as_ref()
                .map_or(ShowFilterRef::Absent, ShowFilterRef::Present);
            DdlLower(lo).enter_show_filter(fref);
        }
        St::ShowCharset(sc) => {
            let fref = sc
                .filter
                .as_ref()
                .map_or(ShowFilterRef::Absent, ShowFilterRef::Present);
            DdlLower(lo).enter_show_filter(fref);
        }
        St::ShowColumns { show_options, .. }
        | St::ShowCatalogs { show_options, .. }
        | St::ShowDatabases { show_options, .. }
        | St::ShowSchemas { show_options, .. }
        | St::ShowTables { show_options, .. }
        | St::ShowViews { show_options, .. } => DdlLower(lo).enter_show_options(show_options),
        St::ShowObjects(so) => DdlLower(lo).enter_show_options(&so.show_options),
        match_anchored_leaves!() => StmtLeafLower(lo).enter_anchored_leaf(stmt),
        match_create_leaves!() => DdlLower(lo).enter_keyword_leaf(SqlLabel("CREATE")),
        match_alter_leaves!() => DdlLower(lo).enter_keyword_leaf(SqlLabel("ALTER")),
        match_drop_leaves!() => DdlLower(lo).enter_keyword_leaf(SqlLabel("DROP")),
        match_misc_keyword_leaves!() => StmtLeafLower(lo).enter_misc_keyword_leaf(stmt),
    }
}

/// Module-local non-primary statement lowering cursor wrapping `Lowerer`.
struct OtherStmtLower<'b, 'a, 'ctx, 'src>(&'b mut Lowerer<'a, 'ctx, 'src>);

impl<'a> OtherStmtLower<'_, 'a, '_, '_> {
    /// Zero-length span anchored at `self.0.ctx.bom`.
    const fn empty_span(&self) -> ryo_language::ByteSpan {
        ryo_language::ByteSpan {
            start: self.0.ctx.bom,
            end: self.0.ctx.bom,
        }
    }

    /// Allocate an unnamed `OtherStmt` with an empty initial span anchored at `bom`.
    fn alloc_empty_stmt(
        &mut self,
        keyword: SqlLabel,
        lookback: TokenLookback,
    ) -> super::super::types::SqlNode {
        let init = self.empty_span();
        DdlLower(self.0).alloc_other_stmt(init, NO_NAMES, keyword, lookback)
    }

    /// Lower a `Statement::Merge` with target table, source factor, `ON` expr, clauses, and `OUTPUT`.
    fn enter_merge(&mut self, merge: &'a Merge) {
        let init = self.0.ctx.raw_span(merge.merge_token.0.span);
        let node = DdlLower(self.0).alloc_other_stmt(
            init,
            NO_NAMES,
            SqlLabel("MERGE"),
            TokenLookback(4_usize),
        );
        if let Some(output) = merge.output.as_ref() {
            let items = match output {
                OutputClause::Output { select_items, .. }
                | OutputClause::Returning { select_items, .. } => select_items.as_slice(),
            };
            for item in items.iter().rev() {
                self.0
                    .driver
                    .push_step(LowerStep::AttachAndUnion { parent: node });
                self.0
                    .driver
                    .push_step(LowerStep::Query(QueryStep::EnterSelectItem(item)));
            }
        }
        for clause in merge.clauses.iter().rev() {
            self.push_merge_clause(node, clause);
        }
        DdlLower(self.0).push_stmt_expr(node, &merge.on);
        self.0
            .driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        self.0
            .driver
            .push_step(LowerStep::From(FromStep::EnterFactor(
                &merge.source,
                Role::Relation,
            )));
        self.0
            .driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        self.0
            .driver
            .push_step(LowerStep::From(FromStep::EnterFactor(
                &merge.table,
                Role::Relation,
            )));
    }

    /// Enqueue all child expressions inside one `MERGE` clause onto `self.0.driver`.
    fn push_merge_clause(&mut self, node: super::super::types::SqlNode, clause: &'a MergeClause) {
        match &clause.action {
            MergeAction::Insert(ins) => {
                if let Some(pred) = ins.insert_predicate.as_ref() {
                    DdlLower(self.0).push_stmt_expr(node, pred);
                }
                if let MergeInsertKind::Values(vals) = &ins.kind {
                    for expr in vals
                        .rows
                        .iter()
                        .rev()
                        .flat_map(|row| row.content.iter().rev())
                    {
                        DdlLower(self.0).push_stmt_expr(node, expr);
                    }
                }
            }
            MergeAction::Update(upd) => {
                if let Some(pred) = upd.delete_predicate.as_ref() {
                    DdlLower(self.0).push_stmt_expr(node, pred);
                }
                if let Some(pred) = upd.update_predicate.as_ref() {
                    DdlLower(self.0).push_stmt_expr(node, pred);
                }
                if let MergeUpdateKind::Set(assigns) = &upd.kind {
                    for assign in assigns.iter().rev() {
                        DdlLower(self.0).push_stmt_expr(node, &assign.value);
                    }
                }
            }
            MergeAction::Delete { .. } | MergeAction::DoNothing { .. } => {}
        }
        if let Some(pred) = clause.predicate.as_ref() {
            DdlLower(self.0).push_stmt_expr(node, pred);
        }
    }

    /// Lower a `Statement::Set` including all assignment value expressions.
    fn enter_set(&mut self, set: &'a Set) {
        let init = match set {
            Set::SingleAssignment { variable, .. } => self.0.ctx.object_name_span(variable),
            Set::ParenthesizedAssignments { variables, .. } => variables
                .first()
                .map_or_else(|| self.empty_span(), |var| self.0.ctx.object_name_span(var)),
            Set::MultipleAssignments { assignments } => assignments.first().map_or_else(
                || self.empty_span(),
                |assign| self.0.ctx.object_name_span(&assign.name),
            ),
            Set::SetRole {
                role_name: Some(ident),
                ..
            }
            | Set::SetNames {
                charset_name: ident,
                ..
            } => self.0.ctx.raw_span(ident.span),
            Set::SetSessionAuthorization(_)
            | Set::SetSessionParam(_)
            | Set::SetRole {
                role_name: None, ..
            }
            | Set::SetTimeZone { .. }
            | Set::SetNamesDefault {}
            | Set::SetTransaction { .. } => self.empty_span(),
        };
        let node = DdlLower(self.0).alloc_other_stmt(
            init,
            NO_NAMES,
            SqlLabel("SET"),
            TokenLookback(8_usize),
        );
        match set {
            Set::SingleAssignment { values, .. } | Set::ParenthesizedAssignments { values, .. } => {
                DdlLower(self.0).push_stmt_exprs(node, values);
            }
            Set::MultipleAssignments { assignments } => {
                for assign in assignments.iter().rev() {
                    DdlLower(self.0).push_stmt_expr(node, &assign.value);
                }
            }
            Set::SetTimeZone { value, .. } => DdlLower(self.0).push_stmt_expr(node, value),
            Set::SetSessionAuthorization(_)
            | Set::SetSessionParam(_)
            | Set::SetRole { .. }
            | Set::SetNames { .. }
            | Set::SetNamesDefault {}
            | Set::SetTransaction { .. } => {}
        }
    }

    /// Lower a `DECLARE` statement with all variable initializers and cursor queries.
    fn enter_declare(&mut self, stmts: &'a [sqlparser::ast::Declare]) {
        let mut init = DdlLower(self.0).empty_span();
        for ident in stmts.iter().flat_map(|decl| decl.names.iter()) {
            init = LowerCtx::union_spans(init, self.0.ctx.raw_span(ident.span));
        }
        let node = DdlLower(self.0).alloc_other_stmt(
            init,
            NO_NAMES,
            SqlLabel("DECLARE"),
            TokenLookback(8_usize),
        );
        for decl in stmts.iter().rev() {
            if let Some(query) = decl.for_query.as_ref() {
                DdlLower(self.0).push_stmt_query(node, query);
            }
            if let Some(assign) = decl.assignment.as_ref() {
                let expr = match assign {
                    DeclareAssignment::Expr(val)
                    | DeclareAssignment::Default(val)
                    | DeclareAssignment::DuckAssignment(val)
                    | DeclareAssignment::For(val)
                    | DeclareAssignment::MsSqlAssignment(val) => val,
                };
                DdlLower(self.0).push_stmt_expr(node, expr);
            }
        }
    }

    /// Lower query-bearing and execution utility statements (`Copy`, `CopyIntoSnowflake`, `Directory`, `Declare`, `Cache`, `Unload`, `ExportData`).
    fn enter_data_transfer_stmt(&mut self, stmt: &'a St) {
        if let St::Copy { source, .. } = stmt {
            match source {
                CopySource::Query(query) => {
                    let node = self.alloc_empty_stmt(SqlLabel("COPY"), TokenLookback(8_usize));
                    DdlLower(self.0).push_stmt_query(node, query);
                }
                CopySource::Table { table_name, .. } => {
                    DdlLower(self.0).enter_named_leaf(table_name, SqlLabel("COPY"));
                }
            }
        } else if let St::CopyIntoSnowflake {
            into,
            from_query,
            partition,
            ..
        } = stmt
        {
            let init = self.0.ctx.object_name_span(into);
            let names = self.0.ctx.intern_object_name(into);
            let node = DdlLower(self.0).alloc_other_stmt(
                init,
                names,
                SqlLabel("COPY"),
                TokenLookback(8_usize),
            );
            if let Some(expr) = partition.as_ref() {
                DdlLower(self.0).push_stmt_expr(node, expr);
            }
            if let Some(query) = from_query.as_ref() {
                DdlLower(self.0).push_stmt_query(node, query);
            }
        } else if let St::Directory { source, .. } = stmt {
            let node = self.alloc_empty_stmt(SqlLabel("INSERT"), TokenLookback(16_usize));
            DdlLower(self.0).push_stmt_query(node, source);
        } else if let St::Declare { stmts, .. } = stmt {
            self.enter_declare(stmts);
        } else if let St::Cache {
            table_name, query, ..
        } = stmt
        {
            let init = self.0.ctx.object_name_span(table_name);
            let names = self.0.ctx.intern_object_name(table_name);
            let node = DdlLower(self.0).alloc_other_stmt(
                init,
                names,
                SqlLabel("CACHE"),
                TokenLookback(8_usize),
            );
            if let Some(inner) = query.as_ref() {
                DdlLower(self.0).push_stmt_query(node, inner);
            }
        } else if let St::Unload { query, to, .. } = stmt {
            let init = self.0.ctx.raw_span(to.span);
            let node = DdlLower(self.0).alloc_other_stmt(
                init,
                NO_NAMES,
                SqlLabel("UNLOAD"),
                TokenLookback(8_usize),
            );
            if let Some(inner) = query.as_ref() {
                DdlLower(self.0).push_stmt_query(node, inner);
            }
        } else if let St::ExportData(export) = stmt {
            let node = self.alloc_empty_stmt(SqlLabel("EXPORT"), TokenLookback(16_usize));
            DdlLower(self.0).push_stmt_query(node, &export.query);
        } else {
            // Routed exclusively from `enter_other_statement`.
        }
    }

    /// Lower table-maintenance statements (`Analyze`, `Truncate`, `AttachDatabase`, `OptimizeTable`, `LoadData`).
    fn enter_maintenance_stmt(&mut self, stmt: &'a St) {
        if let St::Analyze(analyze) = stmt {
            let init = analyze
                .table_name
                .as_ref()
                .map_or_else(|| self.empty_span(), |obj| self.0.ctx.object_name_span(obj));
            let node = DdlLower(self.0).alloc_other_stmt(
                init,
                NO_NAMES,
                SqlLabel("ANALYZE"),
                TokenLookback(8_usize),
            );
            if let Some(parts) = analyze.partitions.as_deref() {
                DdlLower(self.0).push_stmt_exprs(node, parts);
            }
        } else if let St::Truncate(trunc) = stmt {
            let init = trunc.table_names.first().map_or_else(
                || self.empty_span(),
                |tbl| self.0.ctx.object_name_span(&tbl.name),
            );
            let node = DdlLower(self.0).alloc_other_stmt(
                init,
                NO_NAMES,
                SqlLabel("TRUNCATE"),
                TokenLookback(8_usize),
            );
            if let Some(parts) = trunc.partitions.as_deref() {
                DdlLower(self.0).push_stmt_exprs(node, parts);
            }
        } else if let St::AttachDatabase {
            schema_name,
            database_file_name,
            ..
        } = stmt
        {
            let init = self.0.ctx.raw_span(schema_name.span);
            let node = DdlLower(self.0).alloc_other_stmt(
                init,
                NO_NAMES,
                SqlLabel("ATTACH"),
                TokenLookback(8_usize),
            );
            DdlLower(self.0).push_stmt_expr(node, database_file_name);
        } else if let St::OptimizeTable {
            name,
            predicate,
            zorder,
            ..
        } = stmt
        {
            let init = self.0.ctx.object_name_span(name);
            let names = self.0.ctx.intern_object_name(name);
            let node = DdlLower(self.0).alloc_other_stmt(
                init,
                names,
                SqlLabel("OPTIMIZE"),
                TokenLookback(8_usize),
            );
            if let Some(exprs) = zorder.as_deref() {
                DdlLower(self.0).push_stmt_exprs(node, exprs);
            }
            if let Some(pred) = predicate.as_ref() {
                DdlLower(self.0).push_stmt_expr(node, pred);
            }
        } else if let St::LoadData {
            table_name,
            partitioned,
            ..
        } = stmt
        {
            let init = self.0.ctx.object_name_span(table_name);
            let names = self.0.ctx.intern_object_name(table_name);
            let node = DdlLower(self.0).alloc_other_stmt(
                init,
                names,
                SqlLabel("LOAD"),
                TokenLookback(12_usize),
            );
            if let Some(parts) = partitioned.as_deref() {
                DdlLower(self.0).push_stmt_exprs(node, parts);
            }
        } else {
            // Routed exclusively from `enter_other_statement`.
        }
    }

    /// Lower execution and inspection statements (`Explain`, `ExplainTable`, `Prepare`, `Execute`, `Assert`, `Call`).
    fn enter_exec_stmt(&mut self, stmt: &'a St) {
        if let St::Explain {
            describe_alias,
            statement,
            ..
        } = stmt
        {
            let node =
                self.alloc_empty_stmt(describe_keyword(*describe_alias), TokenLookback(32_usize));
            DdlLower(self.0).push_child_stmt(node, statement);
        } else if let St::ExplainTable {
            describe_alias,
            table_name,
            ..
        } = stmt
        {
            DdlLower(self.0).enter_named_leaf(table_name, describe_keyword(*describe_alias));
        } else if let St::Prepare {
            name, statement, ..
        } = stmt
        {
            let init = self.0.ctx.raw_span(name.span);
            let node = DdlLower(self.0).alloc_other_stmt(
                init,
                NO_NAMES,
                SqlLabel("PREPARE"),
                TokenLookback(8_usize),
            );
            DdlLower(self.0).push_child_stmt(node, statement);
        } else if let St::Execute {
            name,
            parameters,
            using,
            ..
        } = stmt
        {
            let init = name
                .as_ref()
                .map_or_else(|| self.empty_span(), |obj| self.0.ctx.object_name_span(obj));
            let node = DdlLower(self.0).alloc_other_stmt(
                init,
                NO_NAMES,
                SqlLabel("EXECUTE"),
                TokenLookback(8_usize),
            );
            for item in using.iter().rev() {
                DdlLower(self.0).push_stmt_expr(node, &item.expr);
            }
            DdlLower(self.0).push_stmt_exprs(node, parameters);
        } else if let St::Assert { condition, message } = stmt {
            let node = self.alloc_empty_stmt(SqlLabel("ASSERT"), TokenLookback(4_usize));
            if let Some(msg) = message.as_ref() {
                DdlLower(self.0).push_stmt_expr(node, msg);
            }
            DdlLower(self.0).push_stmt_expr(node, condition);
        } else if let St::Call(func) = stmt {
            let node = self.alloc_empty_stmt(SqlLabel("CALL"), TokenLookback(4_usize));
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            ExprOtherLower(self.0).enter_function(func, Role::None);
        } else {
            // Routed exclusively from `enter_other_statement`.
        }
    }
}
