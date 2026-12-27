//! Lazy AST collection of assignment and walrus `BindingInit` records for `SyntaxProperty::BindingTarget`.

use super::super::super::types::AnnotationOrigin;
use super::super::semantic::{NO_BINDING_IDX, PySemantic};
use super::super::semantic_types::{self, BindingIdx};
use super::{BindingInit, BindingInitTable, DirectName, InitCapture, InitChain, InitId, QualChain};
use compact_str::CompactString;
use ruff_python_ast::{Comprehension, ExceptHandler, Expr, NodeKind as RuffNodeKind, Stmt};
use ruff_text_size::Ranged as _;

/// Extract a `QualChain` from a `Name` or `Attribute` chain rooted at an `Expr::Name`.
fn extract_chain(origin: AnnotationOrigin, mut expr: &Expr) -> InitChain {
    let mut attrs: Vec<CompactString> = Vec::new();
    while let Expr::Attribute(attr) = expr {
        attrs.push(attr.attr.as_str().into());
        expr = attr.value.as_ref();
    }
    let Expr::Name(name) = expr else {
        return InitChain::None;
    };
    attrs.reverse();
    InitChain::Chain(QualChain {
        head: semantic_types::scoped_span(origin, name.range()),
        head_name: name.id.as_str().into(),
        attrs: attrs.into_boxed_slice(),
    })
}

/// Classify a RHS initializer expression into `BindingInit` when it carries a stable target shape.
fn classify_init(origin: AnnotationOrigin, expr: &Expr) -> InitCapture {
    if let Expr::Name(name) = expr {
        InitCapture::Captured(BindingInit::Alias {
            rhs: semantic_types::scoped_span(origin, name.range()),
            chain: extract_chain(origin, expr),
            direct_name: DirectName::Ident(name.id.as_str().into()),
        })
    } else if let Expr::Attribute(attr) = expr {
        InitCapture::Captured(BindingInit::Alias {
            rhs: semantic_types::scoped_span(origin, attr.range()),
            chain: extract_chain(origin, expr),
            direct_name: DirectName::None,
        })
    } else if let Expr::Call(call) = expr {
        if let Expr::Name(name) = call.func.as_ref() {
            InitCapture::Captured(BindingInit::Call {
                func: semantic_types::scoped_span(origin, name.range()),
                chain: extract_chain(origin, call.func.as_ref()),
                direct_name: DirectName::Ident(name.id.as_str().into()),
            })
        } else if let Expr::Attribute(attr) = call.func.as_ref() {
            InitCapture::Captured(BindingInit::Call {
                func: semantic_types::scoped_span(origin, attr.range()),
                chain: extract_chain(origin, call.func.as_ref()),
                direct_name: DirectName::None,
            })
        } else {
            InitCapture::None
        }
    } else if let Expr::StringLiteral(lit) = expr {
        InitCapture::Captured(BindingInit::StringLiteral(semantic_types::span_of(
            lit.range(),
        )))
    } else {
        InitCapture::None
    }
}

/// Closed optional [`InitId`] lazily initialized once for a shared assignment RHS.
#[derive(Clone, Copy)]
enum SharedInit {
    /// RHS has not yet been classified.
    Unchecked,
    /// RHS classified once and stored at `InitId`.
    Stored(InitId),
}

/// Record a shared `BindingInit` for one assignment target `Expr::Name` using `semantic.occurrences`.
fn record_target_init(
    origin: AnnotationOrigin,
    target: &Expr,
    rhs: &Expr,
    semantic: &PySemantic,
    out: &mut BindingInitTable,
) {
    let Expr::Name(name) = target else {
        return;
    };
    let key = semantic_types::target(origin, name.range(), RuffNodeKind::ExprName);
    let Some(&occ) = semantic.occurrences.get(&key) else {
        return;
    };
    if occ.bid == NO_BINDING_IDX {
        return;
    }
    if let InitCapture::Captured(init) = classify_init(origin, rhs) {
        let init_id = out.push_init(init);
        out.by_binding.extend([(BindingIdx(occ.bid), init_id)]);
    }
}

/// Record a single shared `BindingInit` across all `Expr::Name` targets of `a1 = a2 = ... = rhs` in `O(K + L)`.
fn record_assign_targets(
    origin: AnnotationOrigin,
    targets: &[Expr],
    rhs: &Expr,
    semantic: &PySemantic,
    out: &mut BindingInitTable,
) {
    let mut shared = SharedInit::Unchecked;
    for target in targets {
        let Expr::Name(name) = target else {
            continue;
        };
        let key = semantic_types::target(origin, name.range(), RuffNodeKind::ExprName);
        let Some(&occ) = semantic.occurrences.get(&key) else {
            continue;
        };
        if occ.bid == NO_BINDING_IDX {
            continue;
        }
        let init_id = match shared {
            SharedInit::Stored(id) => id,
            SharedInit::Unchecked => match classify_init(origin, rhs) {
                InitCapture::Captured(init) => {
                    let id = out.push_init(init);
                    shared = SharedInit::Stored(id);
                    id
                }
                InitCapture::None => return,
            },
        };
        out.by_binding.extend([(BindingIdx(occ.bid), init_id)]);
    }
}

/// Push comprehension generator sub-expressions onto `expr_stack`.
fn push_comp_exprs<'a>(generators: &'a [Comprehension], expr_stack: &mut Vec<&'a Expr>) {
    for clause in generators {
        expr_stack.push(&clause.iter);
        expr_stack.extend(clause.ifs.iter());
    }
}

/// Push child expressions of container, comprehension, call, and slice nodes onto `expr_stack`.
fn push_compound_init_exprs<'a>(expr: &'a Expr, expr_stack: &mut Vec<&'a Expr>) {
    match expr {
        Expr::Dict(dict) => {
            for item in &dict.items {
                if let Some(key) = &item.key {
                    expr_stack.push(key);
                }
                expr_stack.push(&item.value);
            }
        }
        Expr::Set(set_expr) => expr_stack.extend(set_expr.elts.iter()),
        Expr::List(list) => expr_stack.extend(list.elts.iter()),
        Expr::Tuple(tup) => expr_stack.extend(tup.elts.iter()),
        Expr::ListComp(comp) => {
            expr_stack.push(&comp.elt);
            push_comp_exprs(&comp.generators, expr_stack);
        }
        Expr::SetComp(comp) => {
            expr_stack.push(&comp.elt);
            push_comp_exprs(&comp.generators, expr_stack);
        }
        Expr::Generator(comp) => {
            expr_stack.push(&comp.elt);
            push_comp_exprs(&comp.generators, expr_stack);
        }
        Expr::DictComp(comp) => {
            if let Some(key) = &comp.key {
                expr_stack.push(key);
            }
            expr_stack.push(&comp.value);
            push_comp_exprs(&comp.generators, expr_stack);
        }
        Expr::Compare(cmp) => expr_stack.extend(cmp.operands.iter()),
        Expr::Call(call) => {
            expr_stack.push(&call.func);
            expr_stack.extend(call.arguments.args.iter());
            expr_stack.extend(call.arguments.keywords.iter().map(|kw| &kw.value));
        }
        Expr::Slice(sl) => {
            if let Some(lo) = &sl.lower {
                expr_stack.push(lo);
            }
            if let Some(hi) = &sl.upper {
                expr_stack.push(hi);
            }
            if let Some(step) = &sl.step {
                expr_stack.push(step);
            }
        }
        Expr::Named(_)
        | Expr::BoolOp(_)
        | Expr::BinOp(_)
        | Expr::UnaryOp(_)
        | Expr::Lambda(_)
        | Expr::If(_)
        | Expr::Await(_)
        | Expr::Yield(_)
        | Expr::YieldFrom(_)
        | Expr::Attribute(_)
        | Expr::Subscript(_)
        | Expr::Starred(_)
        | Expr::FString(_)
        | Expr::TString(_)
        | Expr::StringLiteral(_)
        | Expr::BytesLiteral(_)
        | Expr::NumberLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::EllipsisLiteral(_)
        | Expr::Name(_)
        | Expr::IpyEscapeCommand(_) => {}
    }
}

/// Iteratively collect `BindingInit` records for walrus expressions inside `root`.
pub(super) fn collect_expr_inits<'a>(
    origin: AnnotationOrigin,
    root: &'a Expr,
    semantic: &PySemantic,
    expr_stack: &mut Vec<&'a Expr>,
    out: &mut BindingInitTable,
) {
    expr_stack.push(root);
    while let Some(expr) = expr_stack.pop() {
        match expr {
            Expr::Named(named) => {
                record_target_init(origin, &named.target, &named.value, semantic, out);
                expr_stack.push(&named.value);
            }
            Expr::BoolOp(op) => expr_stack.extend(op.values.iter()),
            Expr::BinOp(op) => {
                expr_stack.push(&op.left);
                expr_stack.push(&op.right);
            }
            Expr::UnaryOp(op) => expr_stack.push(&op.operand),
            Expr::Lambda(lam) => {
                if let Some(params) = &lam.parameters {
                    expr_stack.extend(
                        params
                            .posonlyargs
                            .iter()
                            .chain(&params.args)
                            .chain(&params.kwonlyargs)
                            .filter_map(|param| param.default.as_deref()),
                    );
                }
                expr_stack.push(&lam.body);
            }
            Expr::If(cond) => {
                expr_stack.push(&cond.test);
                expr_stack.push(&cond.body);
                expr_stack.push(&cond.orelse);
            }
            Expr::Await(aw) => expr_stack.push(&aw.value),
            Expr::Yield(y) => {
                if let Some(val) = &y.value {
                    expr_stack.push(val);
                }
            }
            Expr::YieldFrom(yf) => expr_stack.push(&yf.value),
            Expr::Attribute(attr) => expr_stack.push(&attr.value),
            Expr::Subscript(sub) => {
                expr_stack.push(&sub.value);
                expr_stack.push(&sub.slice);
            }
            Expr::Starred(st) => expr_stack.push(&st.value),
            Expr::Dict(_)
            | Expr::Set(_)
            | Expr::List(_)
            | Expr::Tuple(_)
            | Expr::ListComp(_)
            | Expr::SetComp(_)
            | Expr::Generator(_)
            | Expr::DictComp(_)
            | Expr::Compare(_)
            | Expr::Call(_)
            | Expr::Slice(_) => push_compound_init_exprs(expr, expr_stack),
            Expr::FString(_)
            | Expr::TString(_)
            | Expr::StringLiteral(_)
            | Expr::BytesLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_)
            | Expr::EllipsisLiteral(_)
            | Expr::Name(_)
            | Expr::IpyEscapeCommand(_) => {}
        }
    }
}

/// Queue control-flow statement bodies and expressions for lazy `BindingInit` collection.
fn collect_control_stmt_inits<'a>(
    stmt: &'a Stmt,
    semantic: &PySemantic,
    stmt_stack: &mut Vec<&'a Stmt>,
    expr_stack: &mut Vec<&'a Expr>,
    out: &mut BindingInitTable,
) {
    let origin = AnnotationOrigin::Main;
    match stmt {
        Stmt::If(stmt_if) => {
            collect_expr_inits(origin, &stmt_if.test, semantic, expr_stack, out);
            for clause in stmt_if.elif_else_clauses.iter().rev() {
                stmt_stack.extend(clause.body.iter().rev());
                if let Some(test) = &clause.test {
                    collect_expr_inits(origin, test, semantic, expr_stack, out);
                }
            }
            stmt_stack.extend(stmt_if.body.iter().rev());
        }
        Stmt::For(stmt_for) => {
            collect_expr_inits(origin, &stmt_for.iter, semantic, expr_stack, out);
            stmt_stack.extend(stmt_for.orelse.iter().rev());
            stmt_stack.extend(stmt_for.body.iter().rev());
        }
        Stmt::While(stmt_while) => {
            collect_expr_inits(origin, &stmt_while.test, semantic, expr_stack, out);
            stmt_stack.extend(stmt_while.orelse.iter().rev());
            stmt_stack.extend(stmt_while.body.iter().rev());
        }
        Stmt::With(stmt_with) => {
            for item in &stmt_with.items {
                collect_expr_inits(origin, &item.context_expr, semantic, expr_stack, out);
            }
            stmt_stack.extend(stmt_with.body.iter().rev());
        }
        Stmt::Try(stmt_try) => {
            stmt_stack.extend(stmt_try.finalbody.iter().rev());
            stmt_stack.extend(stmt_try.orelse.iter().rev());
            for handler in stmt_try.handlers.iter().rev() {
                let ExceptHandler::ExceptHandler(except_handler) = handler;
                stmt_stack.extend(except_handler.body.iter().rev());
            }
            stmt_stack.extend(stmt_try.body.iter().rev());
        }
        Stmt::Match(stmt_match) => {
            collect_expr_inits(origin, &stmt_match.subject, semantic, expr_stack, out);
            for case in stmt_match.cases.iter().rev() {
                stmt_stack.extend(case.body.iter().rev());
                if let Some(guard) = &case.guard {
                    collect_expr_inits(origin, guard, semantic, expr_stack, out);
                }
            }
        }
        Stmt::FunctionDef(_)
        | Stmt::ClassDef(_)
        | Stmt::Assign(_)
        | Stmt::AnnAssign(_)
        | Stmt::AugAssign(_)
        | Stmt::Return(_)
        | Stmt::Expr(_)
        | Stmt::Assert(_)
        | Stmt::Raise(_)
        | Stmt::Import(_)
        | Stmt::ImportFrom(_)
        | Stmt::TypeAlias(_)
        | Stmt::Delete(_)
        | Stmt::Global(_)
        | Stmt::Nonlocal(_)
        | Stmt::Pass(_)
        | Stmt::Break(_)
        | Stmt::Continue(_)
        | Stmt::IpyEscapeCommand(_) => {}
    }
}

/// Collect `BindingInit` records from one non-control statement and queue nested bodies.
fn collect_one_stmt_init<'a>(
    stmt: &'a Stmt,
    semantic: &PySemantic,
    stmt_stack: &mut Vec<&'a Stmt>,
    expr_stack: &mut Vec<&'a Expr>,
    out: &mut BindingInitTable,
) {
    let origin = AnnotationOrigin::Main;
    match stmt {
        Stmt::Assign(asg) => {
            record_assign_targets(origin, &asg.targets, &asg.value, semantic, out);
            collect_expr_inits(origin, &asg.value, semantic, expr_stack, out);
        }
        Stmt::AnnAssign(ann) => {
            if let Some(value) = &ann.value {
                record_target_init(origin, &ann.target, value, semantic, out);
                collect_expr_inits(origin, value, semantic, expr_stack, out);
            }
        }
        Stmt::FunctionDef(def) => {
            for dec in &def.decorator_list {
                collect_expr_inits(origin, &dec.expression, semantic, expr_stack, out);
            }
            for param in def
                .parameters
                .posonlyargs
                .iter()
                .chain(&def.parameters.args)
                .chain(&def.parameters.kwonlyargs)
            {
                if let Some(default) = &param.default {
                    collect_expr_inits(origin, default, semantic, expr_stack, out);
                }
            }
            stmt_stack.extend(def.body.iter().rev());
        }
        Stmt::ClassDef(cls) => {
            for dec in &cls.decorator_list {
                collect_expr_inits(origin, &dec.expression, semantic, expr_stack, out);
            }
            stmt_stack.extend(cls.body.iter().rev());
        }
        Stmt::If(_)
        | Stmt::For(_)
        | Stmt::While(_)
        | Stmt::With(_)
        | Stmt::Try(_)
        | Stmt::Match(_) => {
            collect_control_stmt_inits(stmt, semantic, stmt_stack, expr_stack, out);
        }
        Stmt::Expr(expr_stmt) => {
            collect_expr_inits(origin, &expr_stmt.value, semantic, expr_stack, out);
        }
        Stmt::Return(ret) => {
            if let Some(val) = &ret.value {
                collect_expr_inits(origin, val, semantic, expr_stack, out);
            }
        }
        Stmt::AugAssign(aug) => {
            collect_expr_inits(origin, &aug.value, semantic, expr_stack, out);
        }
        Stmt::Assert(stmt_assert) => {
            collect_expr_inits(origin, &stmt_assert.test, semantic, expr_stack, out);
            if let Some(msg) = &stmt_assert.msg {
                collect_expr_inits(origin, msg, semantic, expr_stack, out);
            }
        }
        Stmt::Raise(raise) => {
            if let Some(exc) = &raise.exc {
                collect_expr_inits(origin, exc, semantic, expr_stack, out);
            }
            if let Some(cause) = &raise.cause {
                collect_expr_inits(origin, cause, semantic, expr_stack, out);
            }
        }
        Stmt::Import(_)
        | Stmt::ImportFrom(_)
        | Stmt::TypeAlias(_)
        | Stmt::Delete(_)
        | Stmt::Global(_)
        | Stmt::Nonlocal(_)
        | Stmt::Pass(_)
        | Stmt::Break(_)
        | Stmt::Continue(_)
        | Stmt::IpyEscapeCommand(_) => {}
    }
}

/// Iteratively walk statements collecting assignment & walrus `BindingInit` records.
pub(super) fn collect_stmt_inits(
    stmts: &[Stmt],
    semantic: &PySemantic,
    out: &mut BindingInitTable,
) {
    let mut stmt_stack: Vec<&Stmt> = Vec::with_capacity(stmts.len());
    let mut expr_stack: Vec<&Expr> = Vec::new();
    stmt_stack.extend(stmts.iter().rev());
    while let Some(stmt) = stmt_stack.pop() {
        collect_one_stmt_init(stmt, semantic, &mut stmt_stack, &mut expr_stack, out);
    }
}
