//! Iterative O(1)-stack AST dismantler for owned `ruff_python_ast` trees.
//!
//! `ruff_python_ast` stores recursive `Box<Expr>`, `ThinVec<Stmt>`, `Box<Pattern>`, and
//! `Box<InterpolatedStringFormatSpec>` children whose compiler-generated `Drop` recurses linearly
//! with AST depth (overflowing an 8 MiB native stack on ~300,000-operator chains). Moving child
//! nodes onto a heap worklist before dropping parent shells guarantees constant native stack usage.

use ruff_python_ast::{
    Arguments, AtomicNodeIndex, Comprehension, Decorator, ExceptHandler, Expr, ExprNoneLiteral,
    FStringPartMut, InterpolatedStringElement, InterpolatedStringElements, Mod, ModExpression,
    Parameters, Pattern, Stmt, TypeParam, TypeParams,
};
use ruff_python_parser::Parsed;
use ruff_text_size::{TextRange, TextSize};
use ryo_language::connection::errors::WalkError;

/// Heap worklist item dismantled iteratively without native-stack recursion.
enum DismantleWork {
    /// Statement node whose nested statements, expressions, and patterns must be extracted.
    Stmt(Stmt),
    /// Expression node whose nested expressions and interpolated strings must be extracted.
    Expr(Expr),
    /// Structural `match` pattern whose nested patterns and expressions must be extracted.
    Pattern(Pattern),
    /// Boxed interpolated string elements (`FString`, `TString`, or nested `FormatSpec`).
    Interp(InterpolatedStringElements),
}

/// Owned state inside [`GuardedParsedMod`] ensuring iterative dismantling on drop.
enum OwnedParsedMod {
    /// Live parsed module borrowed during a single file walk.
    Live(Parsed<Mod>),
    /// Already extracted and dismantled inside `Drop`.
    Dismantled,
}

/// RAII wrapper around `Parsed<Mod>` that dismantles its AST iteratively on drop.
pub(in super::super) struct GuardedParsedMod(OwnedParsedMod);

impl GuardedParsedMod {
    /// Wrap a freshly parsed Ruff module for O(1)-stack iterative destruction.
    pub(in super::super) const fn new(parsed: Parsed<Mod>) -> Self {
        Self(OwnedParsedMod::Live(parsed))
    }

    /// Borrow the live `Parsed<Mod>` prior to drop.
    pub(in super::super) fn parsed(&self) -> Result<&Parsed<Mod>, WalkError> {
        match &self.0 {
            OwnedParsedMod::Live(parsed) => Ok(parsed),
            OwnedParsedMod::Dismantled => Err(WalkError::Library),
        }
    }
}

impl Drop for GuardedParsedMod {
    fn drop(&mut self) {
        if let OwnedParsedMod::Live(parsed) =
            core::mem::replace(&mut self.0, OwnedParsedMod::Dismantled)
        {
            dismantle_mod(parsed.into_syntax());
        }
    }
}

/// Leaf placeholder used when detaching boxed `Expr` children from borrowed slice slots.
const fn leaf_none_expr() -> Expr {
    Expr::NoneLiteral(ExprNoneLiteral {
        node_index: AtomicNodeIndex::NONE,
        range: TextRange::new(TextSize::new(0_u32), TextSize::new(0_u32)),
    })
}

/// Push all expressions owned by `decorators` onto `stack`.
fn push_decorators(
    decorators: impl IntoIterator<Item = Decorator>,
    stack: &mut Vec<DismantleWork>,
) {
    stack.extend(
        decorators
            .into_iter()
            .map(|dec| DismantleWork::Expr(dec.expression)),
    );
}

/// Push all expressions owned by `args` onto `stack`.
fn push_arguments(args: Arguments, stack: &mut Vec<DismantleWork>) {
    stack.extend(args.args.into_iter().map(DismantleWork::Expr));
    stack.extend(
        args.keywords
            .into_iter()
            .map(|kw| DismantleWork::Expr(kw.value)),
    );
}

/// Push all default and annotation expressions owned by `params` onto `stack`.
fn push_parameters(params: Parameters, stack: &mut Vec<DismantleWork>) {
    for param in params
        .posonlyargs
        .into_iter()
        .chain(params.args)
        .chain(params.kwonlyargs)
    {
        if let Some(ann) = param.parameter.annotation {
            stack.push(DismantleWork::Expr(*ann));
        }
        if let Some(def) = param.default {
            stack.push(DismantleWork::Expr(*def));
        }
    }
    if let Some(vararg) = params.vararg
        && let Some(ann) = vararg.annotation
    {
        stack.push(DismantleWork::Expr(*ann));
    }
    if let Some(kwarg) = params.kwarg
        && let Some(ann) = kwarg.annotation
    {
        stack.push(DismantleWork::Expr(*ann));
    }
}

/// Push all bound and default expressions owned by `type_params` onto `stack`.
fn push_type_params(type_params: TypeParams, stack: &mut Vec<DismantleWork>) {
    for param in type_params.type_params {
        match param {
            TypeParam::TypeVar(tv) => {
                if let Some(bound) = tv.bound {
                    stack.push(DismantleWork::Expr(*bound));
                }
                if let Some(def) = tv.default {
                    stack.push(DismantleWork::Expr(*def));
                }
            }
            TypeParam::TypeVarTuple(tvt) => {
                if let Some(def) = tvt.default {
                    stack.push(DismantleWork::Expr(*def));
                }
            }
            TypeParam::ParamSpec(ps) => {
                if let Some(def) = ps.default {
                    stack.push(DismantleWork::Expr(*def));
                }
            }
        }
    }
}

/// Push all expressions owned by comprehension clauses onto `stack`.
fn push_comprehensions(
    comps: impl IntoIterator<Item = Comprehension>,
    stack: &mut Vec<DismantleWork>,
) {
    for comp in comps {
        stack.push(DismantleWork::Expr(comp.target));
        stack.push(DismantleWork::Expr(comp.iter));
        stack.extend(comp.ifs.into_iter().map(DismantleWork::Expr));
    }
}

/// Detach owned interpolated string elements from a mutable f-string/t-string slot.
fn take_interp_elements(slot: &mut InterpolatedStringElements) -> InterpolatedStringElements {
    core::mem::replace(slot, Vec::new().into())
}

/// Extract child expressions and nested format specs from `elements` onto `stack`.
fn dismantle_interp(mut elements: InterpolatedStringElements, stack: &mut Vec<DismantleWork>) {
    for elt in &mut elements {
        if let InterpolatedStringElement::Interpolation(interp) = elt {
            let expr = core::mem::replace(interp.expression.as_mut(), leaf_none_expr());
            stack.push(DismantleWork::Expr(expr));
            if let Some(spec) = interp.format_spec.take() {
                stack.push(DismantleWork::Interp(spec.elements));
            }
        }
    }
}

/// Extract child nodes of control-flow statements (`For`, `While`, `If`, `With`, `Match`, `Try`).
fn dismantle_control_stmt(stmt: Stmt, stack: &mut Vec<DismantleWork>) {
    match stmt {
        Stmt::For(node) => {
            stack.push(DismantleWork::Expr(*node.target));
            stack.push(DismantleWork::Expr(*node.iter));
            stack.extend(node.body.into_iter().map(DismantleWork::Stmt));
            stack.extend(node.orelse.into_iter().map(DismantleWork::Stmt));
        }
        Stmt::While(node) => {
            stack.push(DismantleWork::Expr(*node.test));
            stack.extend(node.body.into_iter().map(DismantleWork::Stmt));
            stack.extend(node.orelse.into_iter().map(DismantleWork::Stmt));
        }
        Stmt::If(node) => {
            stack.push(DismantleWork::Expr(*node.test));
            stack.extend(node.body.into_iter().map(DismantleWork::Stmt));
            for clause in node.elif_else_clauses {
                if let Some(test) = clause.test {
                    stack.push(DismantleWork::Expr(test));
                }
                stack.extend(clause.body.into_iter().map(DismantleWork::Stmt));
            }
        }
        Stmt::With(node) => {
            for item in node.items {
                stack.push(DismantleWork::Expr(item.context_expr));
                if let Some(vars) = item.optional_vars {
                    stack.push(DismantleWork::Expr(*vars));
                }
            }
            stack.extend(node.body.into_iter().map(DismantleWork::Stmt));
        }
        Stmt::Match(node) => {
            stack.push(DismantleWork::Expr(*node.subject));
            for case in node.cases {
                stack.push(DismantleWork::Pattern(case.pattern));
                if let Some(guard) = case.guard {
                    stack.push(DismantleWork::Expr(*guard));
                }
                stack.extend(case.body.into_iter().map(DismantleWork::Stmt));
            }
        }
        Stmt::Try(node) => {
            stack.extend(node.body.into_iter().map(DismantleWork::Stmt));
            for handler in node.handlers {
                let ExceptHandler::ExceptHandler(except_handler) = handler;
                if let Some(ty) = except_handler.type_ {
                    stack.push(DismantleWork::Expr(*ty));
                }
                stack.extend(except_handler.body.into_iter().map(DismantleWork::Stmt));
            }
            stack.extend(node.orelse.into_iter().map(DismantleWork::Stmt));
            stack.extend(node.finalbody.into_iter().map(DismantleWork::Stmt));
        }
        Stmt::FunctionDef(_)
        | Stmt::ClassDef(_)
        | Stmt::Return(_)
        | Stmt::Delete(_)
        | Stmt::TypeAlias(_)
        | Stmt::Assign(_)
        | Stmt::AugAssign(_)
        | Stmt::AnnAssign(_)
        | Stmt::Raise(_)
        | Stmt::Assert(_)
        | Stmt::Import(_)
        | Stmt::ImportFrom(_)
        | Stmt::Global(_)
        | Stmt::Nonlocal(_)
        | Stmt::Expr(_)
        | Stmt::Pass(_)
        | Stmt::Break(_)
        | Stmt::Continue(_)
        | Stmt::IpyEscapeCommand(_) => {}
    }
}

/// Extract child nodes of one [`Stmt`] onto `stack`.
fn dismantle_stmt(stmt: Stmt, stack: &mut Vec<DismantleWork>) {
    match stmt {
        Stmt::FunctionDef(node) => {
            push_decorators(node.decorator_list, stack);
            if let Some(tp) = node.type_params {
                push_type_params(*tp, stack);
            }
            push_parameters(*node.parameters, stack);
            if let Some(ret) = node.returns {
                stack.push(DismantleWork::Expr(*ret));
            }
            stack.extend(node.body.into_iter().map(DismantleWork::Stmt));
        }
        Stmt::ClassDef(node) => {
            push_decorators(node.decorator_list, stack);
            if let Some(tp) = node.type_params {
                push_type_params(*tp, stack);
            }
            if let Some(args) = node.arguments {
                push_arguments(*args, stack);
            }
            stack.extend(node.body.into_iter().map(DismantleWork::Stmt));
        }
        Stmt::Return(node) => {
            if let Some(val) = node.value {
                stack.push(DismantleWork::Expr(*val));
            }
        }
        Stmt::Delete(node) => {
            stack.extend(node.targets.into_iter().map(DismantleWork::Expr));
        }
        Stmt::TypeAlias(node) => {
            stack.push(DismantleWork::Expr(*node.name));
            if let Some(tp) = node.type_params {
                push_type_params(*tp, stack);
            }
            stack.push(DismantleWork::Expr(*node.value));
        }
        Stmt::Assign(node) => {
            stack.extend(node.targets.into_iter().map(DismantleWork::Expr));
            stack.push(DismantleWork::Expr(*node.value));
        }
        Stmt::AugAssign(node) => {
            stack.push(DismantleWork::Expr(*node.target));
            stack.push(DismantleWork::Expr(*node.value));
        }
        Stmt::AnnAssign(node) => {
            stack.push(DismantleWork::Expr(*node.target));
            stack.push(DismantleWork::Expr(*node.annotation));
            if let Some(val) = node.value {
                stack.push(DismantleWork::Expr(*val));
            }
        }
        Stmt::For(_)
        | Stmt::While(_)
        | Stmt::If(_)
        | Stmt::With(_)
        | Stmt::Match(_)
        | Stmt::Try(_) => dismantle_control_stmt(stmt, stack),
        Stmt::Raise(node) => {
            if let Some(exc) = node.exc {
                stack.push(DismantleWork::Expr(*exc));
            }
            if let Some(cause) = node.cause {
                stack.push(DismantleWork::Expr(*cause));
            }
        }
        Stmt::Assert(node) => {
            stack.push(DismantleWork::Expr(*node.test));
            if let Some(msg) = node.msg {
                stack.push(DismantleWork::Expr(*msg));
            }
        }
        Stmt::Expr(node) => stack.push(DismantleWork::Expr(*node.value)),
        Stmt::Import(_)
        | Stmt::ImportFrom(_)
        | Stmt::Global(_)
        | Stmt::Nonlocal(_)
        | Stmt::Pass(_)
        | Stmt::Break(_)
        | Stmt::Continue(_)
        | Stmt::IpyEscapeCommand(_) => {}
    }
}

/// Extract child nodes of collection, comprehension, call, and interpolated-string expressions.
fn dismantle_compound_expr(expr: Expr, stack: &mut Vec<DismantleWork>) {
    match expr {
        Expr::Dict(node) => {
            for item in node.items {
                if let Some(key) = item.key {
                    stack.push(DismantleWork::Expr(key));
                }
                stack.push(DismantleWork::Expr(item.value));
            }
        }
        Expr::Set(node) => stack.extend(node.elts.into_iter().map(DismantleWork::Expr)),
        Expr::List(node) => stack.extend(node.elts.into_iter().map(DismantleWork::Expr)),
        Expr::Tuple(node) => stack.extend(node.elts.into_iter().map(DismantleWork::Expr)),
        Expr::ListComp(node) => {
            stack.push(DismantleWork::Expr(*node.elt));
            push_comprehensions(node.generators, stack);
        }
        Expr::SetComp(node) => {
            stack.push(DismantleWork::Expr(*node.elt));
            push_comprehensions(node.generators, stack);
        }
        Expr::DictComp(node) => {
            if let Some(key) = node.key {
                stack.push(DismantleWork::Expr(*key));
            }
            stack.push(DismantleWork::Expr(*node.value));
            push_comprehensions(node.generators, stack);
        }
        Expr::Generator(node) => {
            stack.push(DismantleWork::Expr(*node.elt));
            push_comprehensions(node.generators, stack);
        }
        Expr::Call(node) => {
            stack.push(DismantleWork::Expr(*node.func));
            push_arguments(node.arguments, stack);
        }
        Expr::FString(mut node) => {
            for part in &mut node.value {
                if let FStringPartMut::FString(fstr) = part {
                    stack.push(DismantleWork::Interp(take_interp_elements(
                        &mut fstr.elements,
                    )));
                }
            }
        }
        Expr::TString(mut node) => {
            for tstr in &mut node.value {
                stack.push(DismantleWork::Interp(take_interp_elements(
                    &mut tstr.elements,
                )));
            }
        }
        Expr::Slice(node) => {
            if let Some(lo) = node.lower {
                stack.push(DismantleWork::Expr(*lo));
            }
            if let Some(hi) = node.upper {
                stack.push(DismantleWork::Expr(*hi));
            }
            if let Some(step) = node.step {
                stack.push(DismantleWork::Expr(*step));
            }
        }
        Expr::BoolOp(_)
        | Expr::Named(_)
        | Expr::BinOp(_)
        | Expr::UnaryOp(_)
        | Expr::Lambda(_)
        | Expr::If(_)
        | Expr::Await(_)
        | Expr::Yield(_)
        | Expr::YieldFrom(_)
        | Expr::Compare(_)
        | Expr::Attribute(_)
        | Expr::Subscript(_)
        | Expr::Starred(_)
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

/// Extract child nodes of one [`Expr`] onto `stack`.
fn dismantle_expr(expr: Expr, stack: &mut Vec<DismantleWork>) {
    match expr {
        Expr::BoolOp(node) => stack.extend(node.values.into_iter().map(DismantleWork::Expr)),
        Expr::Named(node) => {
            stack.push(DismantleWork::Expr(*node.target));
            stack.push(DismantleWork::Expr(*node.value));
        }
        Expr::BinOp(node) => {
            stack.push(DismantleWork::Expr(*node.left));
            stack.push(DismantleWork::Expr(*node.right));
        }
        Expr::UnaryOp(node) => stack.push(DismantleWork::Expr(*node.operand)),
        Expr::Lambda(node) => {
            if let Some(params) = node.parameters {
                push_parameters(*params, stack);
            }
            stack.push(DismantleWork::Expr(*node.body));
        }
        Expr::If(node) => {
            stack.push(DismantleWork::Expr(*node.test));
            stack.push(DismantleWork::Expr(*node.body));
            stack.push(DismantleWork::Expr(*node.orelse));
        }
        Expr::Await(node) => stack.push(DismantleWork::Expr(*node.value)),
        Expr::Yield(node) => {
            if let Some(val) = node.value {
                stack.push(DismantleWork::Expr(*val));
            }
        }
        Expr::YieldFrom(node) => stack.push(DismantleWork::Expr(*node.value)),
        Expr::Compare(node) => {
            stack.extend(node.operands.into_iter().map(DismantleWork::Expr));
        }
        Expr::Attribute(node) => stack.push(DismantleWork::Expr(*node.value)),
        Expr::Subscript(node) => {
            stack.push(DismantleWork::Expr(*node.value));
            stack.push(DismantleWork::Expr(*node.slice));
        }
        Expr::Starred(node) => stack.push(DismantleWork::Expr(*node.value)),
        Expr::Dict(_)
        | Expr::Set(_)
        | Expr::List(_)
        | Expr::Tuple(_)
        | Expr::ListComp(_)
        | Expr::SetComp(_)
        | Expr::DictComp(_)
        | Expr::Generator(_)
        | Expr::Call(_)
        | Expr::FString(_)
        | Expr::TString(_)
        | Expr::Slice(_) => dismantle_compound_expr(expr, stack),
        Expr::StringLiteral(_)
        | Expr::BytesLiteral(_)
        | Expr::NumberLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::EllipsisLiteral(_)
        | Expr::Name(_)
        | Expr::IpyEscapeCommand(_) => {}
    }
}

/// Extract child nodes of one [`Pattern`] onto `stack`.
fn dismantle_pattern(pat: Pattern, stack: &mut Vec<DismantleWork>) {
    match pat {
        Pattern::MatchValue(node) => stack.push(DismantleWork::Expr(*node.value)),
        Pattern::MatchSequence(node) => {
            stack.extend(node.patterns.into_iter().map(DismantleWork::Pattern));
        }
        Pattern::MatchMapping(node) => {
            stack.extend(node.keys.into_iter().map(DismantleWork::Expr));
            stack.extend(node.patterns.into_iter().map(DismantleWork::Pattern));
        }
        Pattern::MatchClass(node) => {
            stack.push(DismantleWork::Expr(*node.cls));
            stack.extend(
                node.arguments
                    .patterns
                    .into_iter()
                    .map(DismantleWork::Pattern),
            );
            stack.extend(
                node.arguments
                    .keywords
                    .into_iter()
                    .map(|kw| DismantleWork::Pattern(kw.pattern)),
            );
        }
        Pattern::MatchAs(node) => {
            if let Some(inner) = node.pattern {
                stack.push(DismantleWork::Pattern(*inner));
            }
        }
        Pattern::MatchOr(node) => {
            stack.extend(node.patterns.into_iter().map(DismantleWork::Pattern));
        }
        Pattern::MatchSingleton(_) | Pattern::MatchStar(_) => {}
    }
}

/// Drain `stack` completely in O(1) native stack space.
fn drain(mut stack: Vec<DismantleWork>) {
    while let Some(item) = stack.pop() {
        match item {
            DismantleWork::Stmt(stmt) => dismantle_stmt(stmt, &mut stack),
            DismantleWork::Expr(expr) => dismantle_expr(expr, &mut stack),
            DismantleWork::Pattern(pat) => dismantle_pattern(pat, &mut stack),
            DismantleWork::Interp(elements) => dismantle_interp(elements, &mut stack),
        }
    }
}

/// Iteratively dismantle an owned `ruff_python_ast::Mod` in O(1) native stack space.
pub(in super::super) fn dismantle_mod(module: Mod) {
    let mut stack = Vec::new();
    match module {
        Mod::Module(mod_body) => {
            stack.extend(mod_body.body.into_iter().map(DismantleWork::Stmt));
        }
        Mod::Expression(expr_mod) => {
            stack.push(DismantleWork::Expr(*expr_mod.body));
        }
    }
    drain(stack);
}

/// Iteratively dismantle an owned `ruff_python_ast::ModExpression` in O(1) native stack space.
pub(in super::super) fn dismantle_mod_expr(module: ModExpression) {
    drain(vec![DismantleWork::Expr(*module.body)]);
}
