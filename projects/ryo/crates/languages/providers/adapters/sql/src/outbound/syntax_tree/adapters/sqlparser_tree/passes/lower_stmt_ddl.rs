//! Exhaustive iterative lowering of DDL, procedural, `SHOW`, and leaf `OtherStmt` variants.

use super::super::constants::{
    STMT_KW_ALTER, STMT_KW_BEGIN, STMT_KW_CASE, STMT_KW_CREATE, STMT_KW_IF, STMT_KW_PRINT,
    STMT_KW_RAISE, STMT_KW_RAISERROR, STMT_KW_RETURN, STMT_KW_SHOW, STMT_KW_START, STMT_KW_THROW,
    STMT_KW_WAITFOR, STMT_KW_WHILE,
};
use super::super::schemas;
use super::super::types::{
    AlterViewOpRef, DecodedRange, ObjectNames, OptionalCollateExpr, SqlLabel, SqlNode,
    TokenLookback,
};
use super::builder::SqlLowerCtx;
use super::lower_state::{ClauseStep, ExprStep, LowerStep, Lowerer, QueryStep, ShowFilterRef};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use ryo_language::ByteSpan;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use sqlparser::ast::{
    AlterColumnOperation, AlterPolicyOperation, AlterView, ConditionalStatementBlock,
    ConditionalStatements, CreateFunction, CreateFunctionBody, CreateProcedureBody,
    CreateRuleAction, Expr, Ident, MacroDefinition, ObjectName, Query, RaiseStatementValue,
    ReturnStatementValue, SchemaName, ShowStatementFilter, ShowStatementFilterPosition,
    ShowStatementOptions, SqlOption, Statement as St,
};

/// Empty `ObjectNames` constant for unnamed `OtherStmt` productions.
pub(super) const NO_NAMES: ObjectNames = ObjectNames {
    simple: DecodedRange::Absent,
    qualified: DecodedRange::Absent,
};

/// Empty initial span anchored at `lo.ctx.bom` before children or prefix keywords union into it.
pub(super) const fn empty_span(lo: &Lowerer<'_, '_, '_>) -> ByteSpan {
    ByteSpan {
        start: lo.ctx.bom,
        end: lo.ctx.bom,
    }
}

/// Allocate an `OtherStmt` container with `init_span` and schedule `EmitNode` + prefix anchoring.
pub(super) fn alloc_other_stmt(
    lo: &mut Lowerer<'_, '_, '_>,
    init_span: ByteSpan,
    names: ObjectNames,
    keyword: SqlLabel,
    lookback: TokenLookback,
) -> SqlNode {
    let node = lo.ctx.alloc_node(
        Node::OtherStmt,
        Role::None,
        init_span,
        NodeOperator::Absent,
        names.simple,
        names.qualified,
    );
    lo.driver.push_step(LowerStep::EmitNode(node));
    lo.driver.push_step(LowerStep::FinishStmtPrefix {
        node,
        keyword,
        lookback,
    });
    node
}

/// Allocate and schedule a childless `OtherStmt` leaf anchored by `init_span` and `keyword`.
pub(super) fn schedule_other_stmt(
    lo: &mut Lowerer<'_, '_, '_>,
    init_span: ByteSpan,
    names: ObjectNames,
    keyword: SqlLabel,
    lookback: TokenLookback,
) {
    let node = lo.ctx.alloc_node(
        Node::OtherStmt,
        Role::None,
        init_span,
        NodeOperator::Absent,
        names.simple,
        names.qualified,
    );
    lo.driver.push_step(LowerStep::EmitNode(node));
    lo.driver.push_step(LowerStep::FinishStmtPrefix {
        node,
        keyword,
        lookback,
    });
}

/// Attach a child `Expr` to `parent` and union its span.
pub(super) fn push_stmt_expr<'a>(lo: &mut Lowerer<'a, '_, '_>, parent: SqlNode, expr: &'a Expr) {
    lo.driver.push_step(LowerStep::AttachAndUnion { parent });
    lo.driver
        .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::None)));
}

/// Attach a slice of child `Expr`s to `parent` in source order.
pub(super) fn push_stmt_exprs<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    parent: SqlNode,
    exprs: &'a [Expr],
) {
    for expr in exprs.iter().rev() {
        push_stmt_expr(lo, parent, expr);
    }
}

/// Attach a child `Query` to `parent` and union its span.
pub(super) fn push_stmt_query<'a>(lo: &mut Lowerer<'a, '_, '_>, parent: SqlNode, query: &'a Query) {
    lo.driver.push_step(LowerStep::AttachAndUnion { parent });
    lo.driver
        .push_step(LowerStep::Query(QueryStep::EnterQuery(query, Role::Body)));
}

/// Attach a child `Statement` to `parent` and union its span.
pub(super) fn push_child_stmt<'a>(lo: &mut Lowerer<'a, '_, '_>, parent: SqlNode, stmt: &'a St) {
    lo.driver.push_step(LowerStep::AttachAndUnion { parent });
    lo.driver.push_step(LowerStep::EnterStatement(stmt));
}

/// Attach a slice of child `Statement`s to `parent` in source order.
pub(super) fn push_child_stmts<'a>(lo: &mut Lowerer<'a, '_, '_>, parent: SqlNode, stmts: &'a [St]) {
    for stmt in stmts.iter().rev() {
        push_child_stmt(lo, parent, stmt);
    }
}

/// Attach statements from a `ConditionalStatements` block to `parent` in source order.
pub(super) fn push_cond_stmts<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    parent: SqlNode,
    stmts: &'a ConditionalStatements,
) {
    let list = match stmts {
        ConditionalStatements::Sequence { statements } => statements.as_slice(),
        ConditionalStatements::BeginEnd(be) => be.statements.as_slice(),
    };
    push_child_stmts(lo, parent, list);
}

/// Attach condition and body statements from one `ConditionalStatementBlock` to `parent`.
pub(super) fn push_cond_block<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    parent: SqlNode,
    block: &'a ConditionalStatementBlock,
) {
    push_cond_stmts(lo, parent, &block.conditional_statements);
    if let Some(cond) = block.condition.as_ref() {
        push_stmt_expr(lo, parent, cond);
    }
}

/// Attach expression-bearing `SqlOption` entries to `parent` in source order.
pub(super) fn push_sql_options<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    parent: SqlNode,
    opts: &'a [SqlOption],
) {
    for opt in opts.iter().rev() {
        match opt {
            SqlOption::KeyValue { value, .. } => push_stmt_expr(lo, parent, value),
            SqlOption::Partition { for_values, .. } => push_stmt_exprs(lo, parent, for_values),
            SqlOption::Clustered(_)
            | SqlOption::Ident(_)
            | SqlOption::Comment(_)
            | SqlOption::TableSpace(_)
            | SqlOption::NamedParenthesizedList(_) => {}
        }
    }
}

/// Lower an `ALTER VIEW` statement including its replacement `AS <query>`, column defaults, and options.
pub(super) fn enter_alter_view<'a>(lo: &mut Lowerer<'a, '_, '_>, view: &'a AlterView) {
    let init = lo.ctx.object_name_span(&view.name);
    let names = lo.ctx.intern_object_name(&view.name);
    let node = alloc_other_stmt(
        lo,
        init,
        names,
        SqlLabel(STMT_KW_ALTER),
        TokenLookback(8_usize),
    );
    match schemas::classify_alter_view_op(&view.operation) {
        AlterViewOpRef::As {
            query,
            with_options,
        } => {
            push_stmt_query(lo, node, query);
            push_sql_options(lo, node, with_options);
        }
        AlterViewOpRef::AlterColumn(op) => match op {
            AlterColumnOperation::SetDefault { value } => push_stmt_expr(lo, node, value),
            AlterColumnOperation::SetDataType {
                using: Some(expr), ..
            } => push_stmt_expr(lo, node, expr),
            AlterColumnOperation::SetNotNull
            | AlterColumnOperation::DropNotNull
            | AlterColumnOperation::DropDefault
            | AlterColumnOperation::SetDataType { using: None, .. }
            | AlterColumnOperation::AddGenerated { .. }
            | AlterColumnOperation::GenericOptions { .. } => {}
        },
        AlterViewOpRef::SetOptions(options) => push_sql_options(lo, node, options),
        AlterViewOpRef::Noop => {}
    }
}

/// Lower a `SHOW` statement with optional `ShowStatementFilter`.
pub(super) fn enter_show_filter<'a>(lo: &mut Lowerer<'a, '_, '_>, filter: ShowFilterRef<'a>) {
    let init = empty_span(lo);
    let node = alloc_other_stmt(
        lo,
        init,
        NO_NAMES,
        SqlLabel(STMT_KW_SHOW),
        TokenLookback(12_usize),
    );
    if let ShowFilterRef::Present(ShowStatementFilter::Where(expr)) = filter {
        push_stmt_expr(lo, node, expr);
    }
}

/// Lower a `SHOW` statement with `ShowStatementOptions` (optional `LIMIT` and `WHERE` filter).
pub(super) fn enter_show_options<'a>(lo: &mut Lowerer<'a, '_, '_>, opts: &'a ShowStatementOptions) {
    let init = empty_span(lo);
    let node = alloc_other_stmt(
        lo,
        init,
        NO_NAMES,
        SqlLabel(STMT_KW_SHOW),
        TokenLookback(16_usize),
    );
    if let Some(lim) = opts.limit.as_ref() {
        push_stmt_expr(lo, node, lim);
    }
    if let Some(
        ShowStatementFilterPosition::Infix(ShowStatementFilter::Where(expr))
        | ShowStatementFilterPosition::Suffix(ShowStatementFilter::Where(expr)),
    ) = opts.filter_position.as_ref()
    {
        push_stmt_expr(lo, node, expr);
    }
}

/// Lower a named DDL/DCL leaf statement whose primary anchor is an `ObjectName`.
pub(super) fn enter_named_leaf(lo: &mut Lowerer<'_, '_, '_>, name: &ObjectName, keyword: SqlLabel) {
    let init = lo.ctx.object_name_span(name);
    let names = lo.ctx.intern_object_name(name);
    schedule_other_stmt(lo, init, names, keyword, TokenLookback(12_usize));
}

/// Lower an unnamed leaf statement anchored by its leading SQL keyword via `stmt_cursor`.
pub(super) fn enter_keyword_leaf(lo: &mut Lowerer<'_, '_, '_>, keyword: SqlLabel) {
    let init = empty_span(lo);
    schedule_other_stmt(lo, init, NO_NAMES, keyword, TokenLookback(4_usize));
}

/// Lower a leaf statement anchored by a single `Ident` and its leading SQL keyword.
pub(super) fn enter_ident_leaf(lo: &mut Lowerer<'_, '_, '_>, ident: &Ident, keyword: SqlLabel) {
    let init = lo.ctx.raw_span(ident.span);
    schedule_other_stmt(lo, init, NO_NAMES, keyword, TokenLookback(10_usize));
}

/// Lower a `CREATE SCHEMA` statement extracted inside `schemas.rs`.
pub(super) fn enter_create_schema<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    schema_name: &SchemaName,
    default_collate_spec: OptionalCollateExpr<'a>,
) {
    let init = match schema_name {
        SchemaName::Simple(obj) | SchemaName::NamedAuthorization(obj, _) => {
            lo.ctx.object_name_span(obj)
        }
        SchemaName::UnnamedAuthorization(ident) => lo.ctx.raw_span(ident.span),
    };
    let node = alloc_other_stmt(
        lo,
        init,
        NO_NAMES,
        SqlLabel(STMT_KW_CREATE),
        TokenLookback(10_usize),
    );
    if let OptionalCollateExpr::Present(expr) = default_collate_spec {
        push_stmt_expr(lo, node, expr);
    }
}

/// Lower a `Statement::CreateFunction` including parameter defaults and body exprs/stmts/select.
pub(super) fn enter_create_function<'a>(lo: &mut Lowerer<'a, '_, '_>, func: &'a CreateFunction) {
    let init = lo.ctx.object_name_span(&func.name);
    let names = lo.ctx.intern_object_name(&func.name);
    let node = alloc_other_stmt(
        lo,
        init,
        names,
        SqlLabel(STMT_KW_CREATE),
        TokenLookback(10_usize),
    );
    if let Some(body) = func.function_body.as_ref() {
        match body {
            CreateFunctionBody::AsBeforeOptions { body, link_symbol } => {
                if let Some(sym) = link_symbol.as_ref() {
                    push_stmt_expr(lo, node, sym);
                }
                push_stmt_expr(lo, node, body);
            }
            CreateFunctionBody::AsAfterOptions(expr)
            | CreateFunctionBody::Return(expr)
            | CreateFunctionBody::AsReturnExpr(expr) => push_stmt_expr(lo, node, expr),
            CreateFunctionBody::AsBeginEnd(be) | CreateFunctionBody::BeginAtomic(be) => {
                push_child_stmts(lo, node, &be.statements);
            }
            CreateFunctionBody::AsReturnSelect(sel) => {
                lo.driver
                    .push_step(LowerStep::AttachAndUnion { parent: node });
                lo.driver
                    .push_step(LowerStep::Query(QueryStep::EnterSelect(sel, Role::Body)));
            }
        }
    }
    if let Some(args) = func.args.as_deref() {
        for arg in args.iter().rev() {
            if let Some(def) = arg.default_expr.as_ref() {
                push_stmt_expr(lo, node, def);
            }
        }
    }
}

/// Lower `CreateProcedure`, `CreateMacro`, `CreateRule`, `CreatePolicy`, and `AlterPolicy`.
pub(super) fn enter_ddl_routines<'a>(lo: &mut Lowerer<'a, '_, '_>, stmt: &'a St) {
    if let St::CreateProcedure {
        name, params, body, ..
    } = stmt
    {
        let init = lo.ctx.object_name_span(name);
        let names = lo.ctx.intern_object_name(name);
        let node = alloc_other_stmt(
            lo,
            init,
            names,
            SqlLabel(STMT_KW_CREATE),
            TokenLookback(8_usize),
        );
        match body {
            CreateProcedureBody::As(stmts) => push_cond_stmts(lo, node, stmts),
            CreateProcedureBody::BeginAtomic(be) => push_child_stmts(lo, node, &be.statements),
        }
        for def in params
            .iter()
            .flatten()
            .rev()
            .filter_map(|param| param.default.as_ref())
        {
            push_stmt_expr(lo, node, def);
        }
    } else if let St::CreateMacro {
        name,
        args,
        definition,
        ..
    } = stmt
    {
        let init = lo.ctx.object_name_span(name);
        let names = lo.ctx.intern_object_name(name);
        let node = alloc_other_stmt(
            lo,
            init,
            names,
            SqlLabel(STMT_KW_CREATE),
            TokenLookback(8_usize),
        );
        match definition {
            MacroDefinition::Expr(expr) => push_stmt_expr(lo, node, expr),
            MacroDefinition::Table(query) => push_stmt_query(lo, node, query),
        }
        for def in args
            .iter()
            .flatten()
            .rev()
            .filter_map(|arg| arg.default_expr.as_ref())
        {
            push_stmt_expr(lo, node, def);
        }
    } else {
        enter_ddl_rules_and_policies(lo, stmt);
    }
}

/// Lower `CreateRule`, `CreatePolicy`, and `AlterPolicy`.
pub(super) fn enter_ddl_rules_and_policies<'a>(lo: &mut Lowerer<'a, '_, '_>, stmt: &'a St) {
    if let St::CreateRule(rule) = stmt {
        let init = SqlLowerCtx::union_spans(
            lo.ctx.raw_span(rule.name.span),
            lo.ctx.object_name_span(&rule.table_name),
        );
        let node = alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_CREATE),
            TokenLookback(8_usize),
        );
        match &rule.action {
            CreateRuleAction::Nothing => {}
            CreateRuleAction::Statement(inner) => push_child_stmt(lo, node, inner),
            CreateRuleAction::Statements(list) => push_child_stmts(lo, node, list),
        }
        if let Some(cond) = rule.condition.as_ref() {
            push_stmt_expr(lo, node, cond);
        }
    } else if let St::CreatePolicy(pol) = stmt {
        let init = SqlLowerCtx::union_spans(
            lo.ctx.raw_span(pol.name.span),
            lo.ctx.object_name_span(&pol.table_name),
        );
        let node = alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_CREATE),
            TokenLookback(8_usize),
        );
        if let Some(expr) = pol.with_check.as_ref() {
            push_stmt_expr(lo, node, expr);
        }
        if let Some(expr) = pol.using.as_ref() {
            push_stmt_expr(lo, node, expr);
        }
    } else if let St::AlterPolicy(pol) = stmt {
        let init = SqlLowerCtx::union_spans(
            lo.ctx.raw_span(pol.name.span),
            lo.ctx.object_name_span(&pol.table_name),
        );
        let node = alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_ALTER),
            TokenLookback(8_usize),
        );
        if let AlterPolicyOperation::Apply {
            using, with_check, ..
        } = &pol.operation
        {
            if let Some(expr) = with_check.as_ref() {
                push_stmt_expr(lo, node, expr);
            }
            if let Some(expr) = using.as_ref() {
                push_stmt_expr(lo, node, expr);
            }
        }
    } else {
        // Routed exclusively from `enter_ddl_routines`.
    }
}

/// Lower `CreateTrigger`, `CreateIndex`, and `CreateDomain`.
pub(super) fn enter_ddl_objects<'a>(lo: &mut Lowerer<'a, '_, '_>, stmt: &'a St) {
    if let St::CreateTrigger(trig) = stmt {
        let init = SqlLowerCtx::union_spans(
            lo.ctx.object_name_span(&trig.name),
            lo.ctx.object_name_span(&trig.table_name),
        );
        let names = lo.ctx.intern_object_name(&trig.name);
        let node = alloc_other_stmt(
            lo,
            init,
            names,
            SqlLabel(STMT_KW_CREATE),
            TokenLookback(10_usize),
        );
        if let Some(stmts) = trig.statements.as_ref() {
            push_cond_stmts(lo, node, stmts);
        }
        if let Some(cond) = trig.condition.as_ref() {
            push_stmt_expr(lo, node, cond);
        }
    } else if let St::CreateIndex(idx) = stmt {
        let init = idx.name.as_ref().map_or_else(
            || lo.ctx.object_name_span(&idx.table_name),
            |name| {
                SqlLowerCtx::union_spans(
                    lo.ctx.object_name_span(name),
                    lo.ctx.object_name_span(&idx.table_name),
                )
            },
        );
        let node = alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_CREATE),
            TokenLookback(10_usize),
        );
        if let Some(pred) = idx.predicate.as_ref() {
            push_stmt_expr(lo, node, pred);
        }
        push_stmt_exprs(lo, node, &idx.with);
        for col in idx.columns.iter().rev() {
            lo.driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            lo.driver
                .push_step(LowerStep::Clause(ClauseStep::FinishOrderByItem(
                    &col.column,
                )));
            lo.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
                &col.column.expr,
                Role::Operand,
            )));
        }
    } else if let St::CreateDomain(dom) = stmt {
        let init = lo.ctx.object_name_span(&dom.name);
        let names = lo.ctx.intern_object_name(&dom.name);
        let node = alloc_other_stmt(
            lo,
            init,
            names,
            SqlLabel(STMT_KW_CREATE),
            TokenLookback(8_usize),
        );
        if let Some(def) = dom.default.as_ref() {
            push_stmt_expr(lo, node, def);
        }
    } else {
        // Routed exclusively from `enter_other_statement`.
    }
}

/// Lower block-structured procedural statements (`Case`, `If`, `While`, `StartTransaction`).
pub(super) fn enter_control_blocks<'a>(lo: &mut Lowerer<'a, '_, '_>, stmt: &'a St) {
    if let St::Case(case_stmt) = stmt {
        let init = SqlLowerCtx::union_spans(
            lo.ctx.raw_span(case_stmt.case_token.0.span),
            lo.ctx.raw_span(case_stmt.end_case_token.0.span),
        );
        let node = alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_CASE),
            TokenLookback(4_usize),
        );
        if let Some(block) = case_stmt.else_block.as_ref() {
            push_cond_block(lo, node, block);
        }
        for block in case_stmt.when_blocks.iter().rev() {
            push_cond_block(lo, node, block);
        }
        if let Some(expr) = case_stmt.match_expr.as_ref() {
            push_stmt_expr(lo, node, expr);
        }
    } else if let St::If(if_stmt) = stmt {
        let mut init = lo.ctx.raw_span(if_stmt.if_block.start_token.0.span);
        if let Some(end_tok) = if_stmt.end_token.as_ref() {
            init = SqlLowerCtx::union_spans(init, lo.ctx.raw_span(end_tok.0.span));
        }
        let node = alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_IF),
            TokenLookback(4_usize),
        );
        if let Some(block) = if_stmt.else_block.as_ref() {
            push_cond_block(lo, node, block);
        }
        for block in if_stmt.elseif_blocks.iter().rev() {
            push_cond_block(lo, node, block);
        }
        push_cond_block(lo, node, &if_stmt.if_block);
    } else if let St::While(whl) = stmt {
        let init = lo.ctx.raw_span(whl.while_block.start_token.0.span);
        let node = alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_WHILE),
            TokenLookback(4_usize),
        );
        push_cond_block(lo, node, &whl.while_block);
    } else if let St::StartTransaction {
        begin,
        statements,
        exception,
        ..
    } = stmt
    {
        let kw = if *begin {
            SqlLabel(STMT_KW_BEGIN)
        } else {
            SqlLabel(STMT_KW_START)
        };
        let init = empty_span(lo);
        let node = alloc_other_stmt(lo, init, NO_NAMES, kw, TokenLookback(8_usize));
        for handler in exception.iter().flatten().rev() {
            push_child_stmts(lo, node, &handler.statements);
        }
        push_child_stmts(lo, node, statements);
    } else {
        // Routed exclusively from `enter_other_statement`.
    }
}

/// Lower procedural expression statements (`Raise`, `RaisError`, `Throw`, `Print`, `WaitFor`, `Return`).
pub(super) fn enter_control_exprs<'a>(lo: &mut Lowerer<'a, '_, '_>, stmt: &'a St) {
    let init = empty_span(lo);
    if let St::Raise(raise) = stmt {
        let node = alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_RAISE),
            TokenLookback(8_usize),
        );
        if let Some(RaiseStatementValue::UsingMessage(expr) | RaiseStatementValue::Expr(expr)) =
            raise.value.as_ref()
        {
            push_stmt_expr(lo, node, expr);
        }
    } else if let St::RaisError {
        message,
        severity,
        state,
        arguments,
        ..
    } = stmt
    {
        let node = alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_RAISERROR),
            TokenLookback(8_usize),
        );
        push_stmt_exprs(lo, node, arguments);
        push_stmt_expr(lo, node, state);
        push_stmt_expr(lo, node, severity);
        push_stmt_expr(lo, node, message);
    } else if let St::Throw(throw_stmt) = stmt {
        let node = alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_THROW),
            TokenLookback(4_usize),
        );
        if let Some(expr) = throw_stmt.state.as_deref() {
            push_stmt_expr(lo, node, expr);
        }
        if let Some(expr) = throw_stmt.message.as_deref() {
            push_stmt_expr(lo, node, expr);
        }
        if let Some(expr) = throw_stmt.error_number.as_deref() {
            push_stmt_expr(lo, node, expr);
        }
    } else if let St::Print(print_stmt) = stmt {
        let node = alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_PRINT),
            TokenLookback(4_usize),
        );
        push_stmt_expr(lo, node, &print_stmt.message);
    } else if let St::WaitFor(wait_stmt) = stmt {
        let node = alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_WAITFOR),
            TokenLookback(8_usize),
        );
        push_stmt_expr(lo, node, &wait_stmt.expr);
    } else if let St::Return(ret) = stmt {
        let node = alloc_other_stmt(
            lo,
            init,
            NO_NAMES,
            SqlLabel(STMT_KW_RETURN),
            TokenLookback(4_usize),
        );
        if let Some(ReturnStatementValue::Expr(expr)) = ret.value.as_ref() {
            push_stmt_expr(lo, node, expr);
        }
    } else {
        // Routed exclusively from `enter_other_statement`.
    }
}
