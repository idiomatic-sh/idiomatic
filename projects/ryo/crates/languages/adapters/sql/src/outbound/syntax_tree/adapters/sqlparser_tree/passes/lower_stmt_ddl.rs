//! Exhaustive iterative lowering of DDL, procedural, `SHOW`, and leaf `OtherStmt` variants.

use super::super::types::{DecodedRange, ObjectNames, SqlLabel, SqlNode, TokenLookback};
use super::builder::LowerCtx;
use super::lower_driver::{LowerStep, Lowerer};
use super::lower_expr::ExprStep;
use super::lower_query::QueryStep;
use super::lower_query_clauses::ClauseStep;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use ryo_language::ByteSpan;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use sqlparser::ast::{
    AlterColumnOperation, AlterPolicyOperation, AlterView, AlterViewOperation,
    ConditionalStatementBlock, ConditionalStatements, CreateFunction, CreateFunctionBody,
    CreateProcedureBody, CreateRuleAction, Expr, Ident, MacroDefinition, ObjectName, Query,
    RaiseStatementValue, ReturnStatementValue, SchemaName, ShowStatementFilter,
    ShowStatementFilterPosition, ShowStatementOptions, SqlOption, Statement as St,
};

/// Empty `ObjectNames` constant for unnamed `OtherStmt` productions.
pub(super) const NO_NAMES: ObjectNames = ObjectNames {
    simple: DecodedRange::Absent,
    qualified: DecodedRange::Absent,
};

/// Closed optional `ShowStatementFilter` reference avoiding bare `Option` in production signatures.
#[derive(Clone, Copy)]
pub(super) enum ShowFilterRef<'a> {
    /// No filter clause present.
    Absent,
    /// Present `SHOW` filter clause.
    Present(&'a ShowStatementFilter),
}

/// Module-local DDL and procedural statement lowering cursor wrapping `Lowerer`.
pub(super) struct DdlLower<'b, 'a, 'ctx, 'src>(pub(super) &'b mut Lowerer<'a, 'ctx, 'src>);

impl<'a> DdlLower<'_, 'a, '_, '_> {
    /// Empty initial span anchored at `self.0.ctx.bom` before children or prefix keywords union into it.
    pub(super) const fn empty_span(&self) -> ByteSpan {
        ByteSpan {
            start: self.0.ctx.bom,
            end: self.0.ctx.bom,
        }
    }

    /// Allocate an `OtherStmt` container with `init_span` and schedule `EmitNode` + prefix anchoring.
    pub(super) fn alloc_other_stmt(
        &mut self,
        init_span: ByteSpan,
        names: ObjectNames,
        keyword: SqlLabel,
        lookback: TokenLookback,
    ) -> SqlNode {
        let node = self.0.ctx.alloc_node(
            Node::OtherStmt,
            Role::None,
            init_span,
            NodeOperator::Absent,
            names.simple,
            names.qualified,
        );
        self.0.driver.push_step(LowerStep::EmitNode(node));
        self.0.driver.push_step(LowerStep::FinishStmtPrefix {
            node,
            keyword,
            lookback,
        });
        node
    }

    /// Allocate and schedule a childless `OtherStmt` leaf anchored by `init_span` and `keyword`.
    pub(super) fn schedule_other_stmt(
        &mut self,
        init_span: ByteSpan,
        names: ObjectNames,
        keyword: SqlLabel,
        lookback: TokenLookback,
    ) {
        let node = self.0.ctx.alloc_node(
            Node::OtherStmt,
            Role::None,
            init_span,
            NodeOperator::Absent,
            names.simple,
            names.qualified,
        );
        self.0.driver.push_step(LowerStep::EmitNode(node));
        self.0.driver.push_step(LowerStep::FinishStmtPrefix {
            node,
            keyword,
            lookback,
        });
    }

    /// Attach a child `Expr` to `parent` and union its span.
    pub(super) fn push_stmt_expr(&mut self, parent: SqlNode, expr: &'a Expr) {
        self.0
            .driver
            .push_step(LowerStep::AttachAndUnion { parent });
        self.0
            .driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::None)));
    }

    /// Attach a slice of child `Expr`s to `parent` in source order.
    pub(super) fn push_stmt_exprs(&mut self, parent: SqlNode, exprs: &'a [Expr]) {
        for expr in exprs.iter().rev() {
            self.push_stmt_expr(parent, expr);
        }
    }

    /// Attach a child `Query` to `parent` and union its span.
    pub(super) fn push_stmt_query(&mut self, parent: SqlNode, query: &'a Query) {
        self.0
            .driver
            .push_step(LowerStep::AttachAndUnion { parent });
        self.0
            .driver
            .push_step(LowerStep::Query(QueryStep::EnterQuery(query, Role::Body)));
    }

    /// Attach a child `Statement` to `parent` and union its span.
    pub(super) fn push_child_stmt(&mut self, parent: SqlNode, stmt: &'a St) {
        self.0
            .driver
            .push_step(LowerStep::AttachAndUnion { parent });
        self.0.driver.push_step(LowerStep::EnterStatement(stmt));
    }

    /// Attach a slice of child `Statement`s to `parent` in source order.
    pub(super) fn push_child_stmts(&mut self, parent: SqlNode, stmts: &'a [St]) {
        for stmt in stmts.iter().rev() {
            self.push_child_stmt(parent, stmt);
        }
    }

    /// Attach statements from a `ConditionalStatements` block to `parent` in source order.
    fn push_cond_stmts(&mut self, parent: SqlNode, stmts: &'a ConditionalStatements) {
        let list = match stmts {
            ConditionalStatements::Sequence { statements } => statements.as_slice(),
            ConditionalStatements::BeginEnd(be) => be.statements.as_slice(),
        };
        self.push_child_stmts(parent, list);
    }

    /// Attach condition and body statements from one `ConditionalStatementBlock` to `parent`.
    fn push_cond_block(&mut self, parent: SqlNode, block: &'a ConditionalStatementBlock) {
        self.push_cond_stmts(parent, &block.conditional_statements);
        if let Some(cond) = block.condition.as_ref() {
            self.push_stmt_expr(parent, cond);
        }
    }

    /// Attach expression-bearing `SqlOption` entries to `parent` in source order.
    fn push_sql_options(&mut self, parent: SqlNode, opts: &'a [SqlOption]) {
        for opt in opts.iter().rev() {
            match opt {
                SqlOption::KeyValue { value, .. } => self.push_stmt_expr(parent, value),
                SqlOption::Partition { for_values, .. } => self.push_stmt_exprs(parent, for_values),
                SqlOption::Clustered(_)
                | SqlOption::Ident(_)
                | SqlOption::Comment(_)
                | SqlOption::TableSpace(_)
                | SqlOption::NamedParenthesizedList(_) => {}
            }
        }
    }

    /// Lower an `ALTER VIEW` statement including its replacement `AS <query>`, column defaults, and options.
    pub(super) fn enter_alter_view(&mut self, view: &'a AlterView) {
        let init = self.0.ctx.object_name_span(&view.name);
        let names = self.0.ctx.intern_object_name(&view.name);
        let node = self.alloc_other_stmt(init, names, SqlLabel("ALTER"), TokenLookback(8_usize));
        match &view.operation {
            AlterViewOperation::As {
                query,
                with_options,
                ..
            } => {
                self.push_stmt_query(node, query);
                self.push_sql_options(node, with_options);
            }
            AlterViewOperation::AlterColumn { op, .. } => match op {
                AlterColumnOperation::SetDefault { value } => self.push_stmt_expr(node, value),
                AlterColumnOperation::SetDataType {
                    using: Some(expr), ..
                } => self.push_stmt_expr(node, expr),
                AlterColumnOperation::SetNotNull
                | AlterColumnOperation::DropNotNull
                | AlterColumnOperation::DropDefault
                | AlterColumnOperation::SetDataType { using: None, .. }
                | AlterColumnOperation::AddGenerated { .. }
                | AlterColumnOperation::GenericOptions { .. } => {}
            },
            AlterViewOperation::SetOptions { options } => self.push_sql_options(node, options),
            AlterViewOperation::OwnerTo(_)
            | AlterViewOperation::RenameColumn { .. }
            | AlterViewOperation::RenameTo { .. }
            | AlterViewOperation::SetSchema { .. }
            | AlterViewOperation::ResetOptions { .. } => {}
        }
    }

    /// Lower a `SHOW` statement with optional `ShowStatementFilter`.
    pub(super) fn enter_show_filter(&mut self, filter: ShowFilterRef<'a>) {
        let node = self.alloc_other_stmt(
            self.empty_span(),
            NO_NAMES,
            SqlLabel("SHOW"),
            TokenLookback(12_usize),
        );
        if let ShowFilterRef::Present(ShowStatementFilter::Where(expr)) = filter {
            self.push_stmt_expr(node, expr);
        }
    }

    /// Lower a `SHOW` statement with `ShowStatementOptions` (optional `LIMIT` and `WHERE` filter).
    pub(super) fn enter_show_options(&mut self, opts: &'a ShowStatementOptions) {
        let node = self.alloc_other_stmt(
            self.empty_span(),
            NO_NAMES,
            SqlLabel("SHOW"),
            TokenLookback(16_usize),
        );
        if let Some(lim) = opts.limit.as_ref() {
            self.push_stmt_expr(node, lim);
        }
        if let Some(
            ShowStatementFilterPosition::Infix(ShowStatementFilter::Where(expr))
            | ShowStatementFilterPosition::Suffix(ShowStatementFilter::Where(expr)),
        ) = opts.filter_position.as_ref()
        {
            self.push_stmt_expr(node, expr);
        }
    }

    /// Lower a named DDL/DCL leaf statement whose primary anchor is an `ObjectName`.
    pub(super) fn enter_named_leaf(&mut self, name: &ObjectName, keyword: SqlLabel) {
        let init = self.0.ctx.object_name_span(name);
        let names = self.0.ctx.intern_object_name(name);
        self.schedule_other_stmt(init, names, keyword, TokenLookback(12_usize));
    }

    /// Lower an unnamed leaf statement anchored by its leading SQL keyword via `stmt_cursor`.
    pub(super) fn enter_keyword_leaf(&mut self, keyword: SqlLabel) {
        self.schedule_other_stmt(self.empty_span(), NO_NAMES, keyword, TokenLookback(4_usize));
    }

    /// Lower a leaf statement anchored by a single `Ident` and its leading SQL keyword.
    pub(super) fn enter_ident_leaf(&mut self, ident: &Ident, keyword: SqlLabel) {
        let init = self.0.ctx.raw_span(ident.span);
        self.schedule_other_stmt(init, NO_NAMES, keyword, TokenLookback(10_usize));
    }

    /// Lower a `Statement::CreateFunction` including parameter defaults and body exprs/stmts/select.
    pub(super) fn enter_create_function(&mut self, func: &'a CreateFunction) {
        let init = self.0.ctx.object_name_span(&func.name);
        let names = self.0.ctx.intern_object_name(&func.name);
        let node = self.alloc_other_stmt(init, names, SqlLabel("CREATE"), TokenLookback(10_usize));
        if let Some(body) = func.function_body.as_ref() {
            match body {
                CreateFunctionBody::AsBeforeOptions { body, link_symbol } => {
                    if let Some(sym) = link_symbol.as_ref() {
                        self.push_stmt_expr(node, sym);
                    }
                    self.push_stmt_expr(node, body);
                }
                CreateFunctionBody::AsAfterOptions(expr)
                | CreateFunctionBody::Return(expr)
                | CreateFunctionBody::AsReturnExpr(expr) => self.push_stmt_expr(node, expr),
                CreateFunctionBody::AsBeginEnd(be) | CreateFunctionBody::BeginAtomic(be) => {
                    self.push_child_stmts(node, &be.statements);
                }
                CreateFunctionBody::AsReturnSelect(sel) => {
                    self.0
                        .driver
                        .push_step(LowerStep::AttachAndUnion { parent: node });
                    self.0
                        .driver
                        .push_step(LowerStep::Query(QueryStep::EnterSelect(sel, Role::Body)));
                }
            }
        }
        if let Some(args) = func.args.as_deref() {
            for arg in args.iter().rev() {
                if let Some(def) = arg.default_expr.as_ref() {
                    self.push_stmt_expr(node, def);
                }
            }
        }
    }

    /// Lower `CreateProcedure`, `CreateMacro`, `CreateRule`, `CreatePolicy`, and `AlterPolicy`.
    pub(super) fn enter_ddl_routines(&mut self, stmt: &'a St) {
        if let St::CreateProcedure {
            name, params, body, ..
        } = stmt
        {
            let init = self.0.ctx.object_name_span(name);
            let names = self.0.ctx.intern_object_name(name);
            let node =
                self.alloc_other_stmt(init, names, SqlLabel("CREATE"), TokenLookback(8_usize));
            match body {
                CreateProcedureBody::As(stmts) => self.push_cond_stmts(node, stmts),
                CreateProcedureBody::BeginAtomic(be) => self.push_child_stmts(node, &be.statements),
            }
            for def in params
                .iter()
                .flatten()
                .rev()
                .filter_map(|param| param.default.as_ref())
            {
                self.push_stmt_expr(node, def);
            }
        } else if let St::CreateMacro {
            name,
            args,
            definition,
            ..
        } = stmt
        {
            let init = self.0.ctx.object_name_span(name);
            let names = self.0.ctx.intern_object_name(name);
            let node =
                self.alloc_other_stmt(init, names, SqlLabel("CREATE"), TokenLookback(8_usize));
            match definition {
                MacroDefinition::Expr(expr) => self.push_stmt_expr(node, expr),
                MacroDefinition::Table(query) => self.push_stmt_query(node, query),
            }
            for def in args
                .iter()
                .flatten()
                .rev()
                .filter_map(|arg| arg.default_expr.as_ref())
            {
                self.push_stmt_expr(node, def);
            }
        } else {
            self.enter_ddl_rules_and_policies(stmt);
        }
    }

    /// Lower `CreateRule`, `CreatePolicy`, and `AlterPolicy`.
    fn enter_ddl_rules_and_policies(&mut self, stmt: &'a St) {
        if let St::CreateRule(rule) = stmt {
            let init = LowerCtx::union_spans(
                self.0.ctx.raw_span(rule.name.span),
                self.0.ctx.object_name_span(&rule.table_name),
            );
            let node =
                self.alloc_other_stmt(init, NO_NAMES, SqlLabel("CREATE"), TokenLookback(8_usize));
            match &rule.action {
                CreateRuleAction::Nothing => {}
                CreateRuleAction::Statement(inner) => self.push_child_stmt(node, inner),
                CreateRuleAction::Statements(list) => self.push_child_stmts(node, list),
            }
            if let Some(cond) = rule.condition.as_ref() {
                self.push_stmt_expr(node, cond);
            }
        } else if let St::CreatePolicy(pol) = stmt {
            let init = LowerCtx::union_spans(
                self.0.ctx.raw_span(pol.name.span),
                self.0.ctx.object_name_span(&pol.table_name),
            );
            let node =
                self.alloc_other_stmt(init, NO_NAMES, SqlLabel("CREATE"), TokenLookback(8_usize));
            if let Some(expr) = pol.with_check.as_ref() {
                self.push_stmt_expr(node, expr);
            }
            if let Some(expr) = pol.using.as_ref() {
                self.push_stmt_expr(node, expr);
            }
        } else if let St::AlterPolicy(pol) = stmt {
            let init = LowerCtx::union_spans(
                self.0.ctx.raw_span(pol.name.span),
                self.0.ctx.object_name_span(&pol.table_name),
            );
            let node =
                self.alloc_other_stmt(init, NO_NAMES, SqlLabel("ALTER"), TokenLookback(8_usize));
            if let AlterPolicyOperation::Apply {
                using, with_check, ..
            } = &pol.operation
            {
                if let Some(expr) = with_check.as_ref() {
                    self.push_stmt_expr(node, expr);
                }
                if let Some(expr) = using.as_ref() {
                    self.push_stmt_expr(node, expr);
                }
            }
        } else {
            // Routed exclusively from `enter_ddl_routines`.
        }
    }

    /// Lower `CreateTrigger`, `CreateIndex`, `CreateSchema`, and `CreateDomain`.
    pub(super) fn enter_ddl_objects(&mut self, stmt: &'a St) {
        if let St::CreateTrigger(trig) = stmt {
            let init = LowerCtx::union_spans(
                self.0.ctx.object_name_span(&trig.name),
                self.0.ctx.object_name_span(&trig.table_name),
            );
            let names = self.0.ctx.intern_object_name(&trig.name);
            let node =
                self.alloc_other_stmt(init, names, SqlLabel("CREATE"), TokenLookback(10_usize));
            if let Some(stmts) = trig.statements.as_ref() {
                self.push_cond_stmts(node, stmts);
            }
            if let Some(cond) = trig.condition.as_ref() {
                self.push_stmt_expr(node, cond);
            }
        } else if let St::CreateIndex(idx) = stmt {
            let init = idx.name.as_ref().map_or_else(
                || self.0.ctx.object_name_span(&idx.table_name),
                |name| {
                    LowerCtx::union_spans(
                        self.0.ctx.object_name_span(name),
                        self.0.ctx.object_name_span(&idx.table_name),
                    )
                },
            );
            let node =
                self.alloc_other_stmt(init, NO_NAMES, SqlLabel("CREATE"), TokenLookback(10_usize));
            if let Some(pred) = idx.predicate.as_ref() {
                self.push_stmt_expr(node, pred);
            }
            self.push_stmt_exprs(node, &idx.with);
            for col in idx.columns.iter().rev() {
                self.0
                    .driver
                    .push_step(LowerStep::AttachAndUnion { parent: node });
                self.0
                    .driver
                    .push_step(LowerStep::Clause(ClauseStep::FinishOrderByItem(
                        &col.column,
                    )));
                self.0.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
                    &col.column.expr,
                    Role::Operand,
                )));
            }
        } else if let St::CreateSchema {
            schema_name,
            default_collate_spec,
            ..
        } = stmt
        {
            let init = match schema_name {
                SchemaName::Simple(obj) | SchemaName::NamedAuthorization(obj, _) => {
                    self.0.ctx.object_name_span(obj)
                }
                SchemaName::UnnamedAuthorization(ident) => self.0.ctx.raw_span(ident.span),
            };
            let node =
                self.alloc_other_stmt(init, NO_NAMES, SqlLabel("CREATE"), TokenLookback(10_usize));
            if let Some(expr) = default_collate_spec.as_ref() {
                self.push_stmt_expr(node, expr);
            }
        } else if let St::CreateDomain(dom) = stmt {
            let init = self.0.ctx.object_name_span(&dom.name);
            let names = self.0.ctx.intern_object_name(&dom.name);
            let node =
                self.alloc_other_stmt(init, names, SqlLabel("CREATE"), TokenLookback(8_usize));
            if let Some(def) = dom.default.as_ref() {
                self.push_stmt_expr(node, def);
            }
        } else {
            // Routed exclusively from `enter_other_statement`.
        }
    }

    /// Lower block-structured procedural statements (`Case`, `If`, `While`, `StartTransaction`).
    pub(super) fn enter_control_blocks(&mut self, stmt: &'a St) {
        if let St::Case(case_stmt) = stmt {
            let init = LowerCtx::union_spans(
                self.0.ctx.raw_span(case_stmt.case_token.0.span),
                self.0.ctx.raw_span(case_stmt.end_case_token.0.span),
            );
            let node =
                self.alloc_other_stmt(init, NO_NAMES, SqlLabel("CASE"), TokenLookback(4_usize));
            if let Some(block) = case_stmt.else_block.as_ref() {
                self.push_cond_block(node, block);
            }
            for block in case_stmt.when_blocks.iter().rev() {
                self.push_cond_block(node, block);
            }
            if let Some(expr) = case_stmt.match_expr.as_ref() {
                self.push_stmt_expr(node, expr);
            }
        } else if let St::If(if_stmt) = stmt {
            let mut init = self.0.ctx.raw_span(if_stmt.if_block.start_token.0.span);
            if let Some(end_tok) = if_stmt.end_token.as_ref() {
                init = LowerCtx::union_spans(init, self.0.ctx.raw_span(end_tok.0.span));
            }
            let node =
                self.alloc_other_stmt(init, NO_NAMES, SqlLabel("IF"), TokenLookback(4_usize));
            if let Some(block) = if_stmt.else_block.as_ref() {
                self.push_cond_block(node, block);
            }
            for block in if_stmt.elseif_blocks.iter().rev() {
                self.push_cond_block(node, block);
            }
            self.push_cond_block(node, &if_stmt.if_block);
        } else if let St::While(whl) = stmt {
            let init = self.0.ctx.raw_span(whl.while_block.start_token.0.span);
            let node =
                self.alloc_other_stmt(init, NO_NAMES, SqlLabel("WHILE"), TokenLookback(4_usize));
            self.push_cond_block(node, &whl.while_block);
        } else if let St::StartTransaction {
            begin,
            statements,
            exception,
            ..
        } = stmt
        {
            let kw = if *begin {
                SqlLabel("BEGIN")
            } else {
                SqlLabel("START")
            };
            let node =
                self.alloc_other_stmt(self.empty_span(), NO_NAMES, kw, TokenLookback(8_usize));
            for handler in exception.iter().flatten().rev() {
                self.push_child_stmts(node, &handler.statements);
            }
            self.push_child_stmts(node, statements);
        } else {
            // Routed exclusively from `enter_other_statement`.
        }
    }

    /// Lower procedural expression statements (`Raise`, `RaisError`, `Throw`, `Print`, `WaitFor`, `Return`).
    pub(super) fn enter_control_exprs(&mut self, stmt: &'a St) {
        if let St::Raise(raise) = stmt {
            let node = self.alloc_other_stmt(
                self.empty_span(),
                NO_NAMES,
                SqlLabel("RAISE"),
                TokenLookback(8_usize),
            );
            if let Some(RaiseStatementValue::UsingMessage(expr) | RaiseStatementValue::Expr(expr)) =
                raise.value.as_ref()
            {
                self.push_stmt_expr(node, expr);
            }
        } else if let St::RaisError {
            message,
            severity,
            state,
            arguments,
            ..
        } = stmt
        {
            let node = self.alloc_other_stmt(
                self.empty_span(),
                NO_NAMES,
                SqlLabel("RAISERROR"),
                TokenLookback(8_usize),
            );
            self.push_stmt_exprs(node, arguments);
            self.push_stmt_expr(node, state);
            self.push_stmt_expr(node, severity);
            self.push_stmt_expr(node, message);
        } else if let St::Throw(throw_stmt) = stmt {
            let node = self.alloc_other_stmt(
                self.empty_span(),
                NO_NAMES,
                SqlLabel("THROW"),
                TokenLookback(4_usize),
            );
            if let Some(expr) = throw_stmt.state.as_deref() {
                self.push_stmt_expr(node, expr);
            }
            if let Some(expr) = throw_stmt.message.as_deref() {
                self.push_stmt_expr(node, expr);
            }
            if let Some(expr) = throw_stmt.error_number.as_deref() {
                self.push_stmt_expr(node, expr);
            }
        } else if let St::Print(print_stmt) = stmt {
            let node = self.alloc_other_stmt(
                self.empty_span(),
                NO_NAMES,
                SqlLabel("PRINT"),
                TokenLookback(4_usize),
            );
            self.push_stmt_expr(node, &print_stmt.message);
        } else if let St::WaitFor(wait_stmt) = stmt {
            let node = self.alloc_other_stmt(
                self.empty_span(),
                NO_NAMES,
                SqlLabel("WAITFOR"),
                TokenLookback(8_usize),
            );
            self.push_stmt_expr(node, &wait_stmt.expr);
        } else if let St::Return(ret) = stmt {
            let node = self.alloc_other_stmt(
                self.empty_span(),
                NO_NAMES,
                SqlLabel("RETURN"),
                TokenLookback(4_usize),
            );
            if let Some(ReturnStatementValue::Expr(expr)) = ret.value.as_ref() {
                self.push_stmt_expr(node, expr);
            }
        } else {
            // Routed exclusively from `enter_other_statement`.
        }
    }
}
