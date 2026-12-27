//! Iterative expression worklist queue operations for `semantic_expr`.

use super::{CompClassCellPolicy, CompElements, ExprWork, TargetBindingKind};
use ruff_python_ast::{Arguments, Comprehension, Expr, FStringPartRef, InterpolatedStringElement};
use ruff_python_semantic::ScopeId;
use ruff_text_size::Ranged as _;

/// Determine the `__class__` cell policy for a list/set/dict comprehension.
fn comp_cell_policy(generators: &[Comprehension]) -> CompClassCellPolicy {
    for clause in generators {
        if clause.is_async {
            return CompClassCellPolicy::AlwaysCell;
        }
    }
    CompClassCellPolicy::PrePep709Only
}

/// Owned LIFO worklist stack for iterative Python expression traversal.
pub(super) struct ExprQueue<'ast> {
    /// Pending work items evaluated in LIFO order.
    pub(super) stack: Vec<ExprWork<'ast>>,
}

impl<'ast> ExprQueue<'ast> {
    /// Construct an empty worklist queue with preallocated capacity.
    pub(super) fn with_capacity(capacity: usize) -> Self {
        Self {
            stack: Vec::with_capacity(capacity),
        }
    }

    /// Construct a worklist queue seeded with one initial work item.
    pub(super) fn from_work(work: ExprWork<'ast>) -> Self {
        Self { stack: vec![work] }
    }

    /// Queue call or class arguments in exact forward evaluation order.
    pub(super) fn push_arguments(&mut self, args: &'ast Arguments) {
        for kw in args.keywords.iter().rev() {
            self.stack.push(ExprWork::Expr(&kw.value));
        }
        for arg in args.args.iter().rev() {
            self.stack.push(ExprWork::Expr(arg));
        }
    }

    /// Queue one trailing comprehension clause in forward evaluation order.
    fn push_comp_clause(&mut self, gen_scope: ScopeId, comp: &'ast Comprehension) {
        self.stack
            .push(ExprWork::RecordRegion(comp.range(), gen_scope));
        self.stack.push(ExprWork::Expr(&comp.iter));
        self.stack
            .push(ExprWork::Target(&comp.target, TargetBindingKind::LoopVar));
        for cond in &comp.ifs {
            self.stack.push(ExprWork::Expr(cond));
        }
    }

    /// Queue interpolated string elements in reverse LIFO order.
    pub(super) fn push_interp_elements(&mut self, elements: &'ast [InterpolatedStringElement]) {
        for elt in elements.iter().rev() {
            if let InterpolatedStringElement::Interpolation(interp) = elt {
                if let Some(spec) = &interp.format_spec {
                    self.stack.push(ExprWork::Interp(&spec.elements));
                }
                self.stack.push(ExprWork::Expr(&interp.expression));
            }
        }
    }

    /// Queue a comprehension's inner target, filters, trailing clauses, and elements after entering `gen_scope`.
    pub(super) fn push_comp_body(
        &mut self,
        gen_scope: ScopeId,
        first: &'ast Comprehension,
        rest: &'ast [Comprehension],
        elts: CompElements<'ast>,
    ) {
        self.stack.push(ExprWork::PopScope);
        let base = self.stack.len();
        self.stack
            .push(ExprWork::RecordRegion(first.target.range(), gen_scope));
        self.stack
            .push(ExprWork::Target(&first.target, TargetBindingKind::LoopVar));
        for cond in &first.ifs {
            self.stack
                .push(ExprWork::RecordRegion(cond.range(), gen_scope));
            self.stack.push(ExprWork::Expr(cond));
        }
        for comp in rest {
            self.push_comp_clause(gen_scope, comp);
        }
        match elts {
            CompElements::Single(elt) => {
                self.stack
                    .push(ExprWork::RecordRegion(elt.range(), gen_scope));
                self.stack.push(ExprWork::Expr(elt));
            }
            CompElements::DictKeyValue(key, value) => {
                self.stack
                    .push(ExprWork::RecordRegion(key.range(), gen_scope));
                self.stack
                    .push(ExprWork::RecordRegion(value.range(), gen_scope));
                self.stack.push(ExprWork::Expr(key));
                self.stack.push(ExprWork::Expr(value));
            }
            CompElements::DictValueOnly(value) => {
                self.stack
                    .push(ExprWork::RecordRegion(value.range(), gen_scope));
                self.stack.push(ExprWork::Expr(value));
            }
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Queue child expressions of compound non-binding Python expressions.
    pub(super) fn push_compound_expr(&mut self, expr: &'ast Expr) {
        match expr {
            Expr::BoolOp(op) => self
                .stack
                .extend(op.values.iter().rev().map(ExprWork::Expr)),
            Expr::BinOp(op) => {
                self.stack.push(ExprWork::Expr(&op.right));
                self.stack.push(ExprWork::Expr(&op.left));
            }
            Expr::UnaryOp(op) => self.stack.push(ExprWork::Expr(&op.operand)),
            Expr::If(cond) => {
                self.stack.push(ExprWork::Expr(&cond.orelse));
                self.stack.push(ExprWork::Expr(&cond.body));
                self.stack.push(ExprWork::Expr(&cond.test));
            }
            Expr::Dict(dict) => {
                for item in dict.items.iter().rev() {
                    self.stack.push(ExprWork::Expr(&item.value));
                    if let Some(key) = &item.key {
                        self.stack.push(ExprWork::Expr(key));
                    }
                }
            }
            Expr::Set(set_expr) => self
                .stack
                .extend(set_expr.elts.iter().rev().map(ExprWork::Expr)),
            Expr::List(list) => self
                .stack
                .extend(list.elts.iter().rev().map(ExprWork::Expr)),
            Expr::Tuple(tup) => self.stack.extend(tup.elts.iter().rev().map(ExprWork::Expr)),
            Expr::Await(await_expr) => self.stack.push(ExprWork::Expr(&await_expr.value)),
            Expr::Yield(yield_expr) => {
                if let Some(val) = &yield_expr.value {
                    self.stack.push(ExprWork::Expr(val));
                }
            }
            Expr::YieldFrom(yield_from) => self.stack.push(ExprWork::Expr(&yield_from.value)),
            Expr::Compare(cmp) => self
                .stack
                .extend(cmp.operands.iter().rev().map(ExprWork::Expr)),
            Expr::Call(call) => {
                self.push_arguments(&call.arguments);
                self.stack.push(ExprWork::Expr(&call.func));
            }
            Expr::FString(fstr) => {
                let base = self.stack.len();
                for part in &fstr.value {
                    if let FStringPartRef::FString(fs) = part {
                        self.stack.push(ExprWork::Interp(&fs.elements));
                    }
                }
                if let Some(added) = self.stack.get_mut(base..) {
                    added.reverse();
                }
            }
            Expr::TString(tstr) => {
                let base = self.stack.len();
                for ts in &tstr.value {
                    self.stack.push(ExprWork::Interp(&ts.elements));
                }
                if let Some(added) = self.stack.get_mut(base..) {
                    added.reverse();
                }
            }
            Expr::Attribute(attr) => self.stack.push(ExprWork::Expr(&attr.value)),
            Expr::Subscript(sub) => {
                self.stack.push(ExprWork::Expr(&sub.slice));
                self.stack.push(ExprWork::Expr(&sub.value));
            }
            Expr::Starred(starred) => self.stack.push(ExprWork::Expr(&starred.value)),
            Expr::Slice(slice) => {
                if let Some(step) = &slice.step {
                    self.stack.push(ExprWork::Expr(step));
                }
                if let Some(hi) = &slice.upper {
                    self.stack.push(ExprWork::Expr(hi));
                }
                if let Some(lo) = &slice.lower {
                    self.stack.push(ExprWork::Expr(lo));
                }
            }
            Expr::Name(_)
            | Expr::Lambda(_)
            | Expr::ListComp(_)
            | Expr::SetComp(_)
            | Expr::DictComp(_)
            | Expr::Generator(_)
            | Expr::Named(_)
            | Expr::StringLiteral(_)
            | Expr::BytesLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_)
            | Expr::EllipsisLiteral(_)
            | Expr::IpyEscapeCommand(_) => {}
        }
    }

    /// Queue a comprehension or walrus expression.
    pub(super) fn push_scoped_expr(&mut self, expr: &'ast Expr) {
        match expr {
            Expr::ListComp(comp) => {
                if let Some((first, rest)) = comp.generators.split_first() {
                    self.stack.push(ExprWork::EnterCompScope {
                        range: comp.range(),
                        cell_policy: comp_cell_policy(&comp.generators),
                        first,
                        rest,
                        elts: CompElements::Single(&comp.elt),
                    });
                    self.stack.push(ExprWork::Expr(&first.iter));
                }
            }
            Expr::SetComp(comp) => {
                if let Some((first, rest)) = comp.generators.split_first() {
                    self.stack.push(ExprWork::EnterCompScope {
                        range: comp.range(),
                        cell_policy: comp_cell_policy(&comp.generators),
                        first,
                        rest,
                        elts: CompElements::Single(&comp.elt),
                    });
                    self.stack.push(ExprWork::Expr(&first.iter));
                }
            }
            Expr::DictComp(comp) => {
                if let Some((first, rest)) = comp.generators.split_first() {
                    let elts = match &comp.key {
                        Some(key_expr) => CompElements::DictKeyValue(key_expr, &comp.value),
                        None => CompElements::DictValueOnly(&comp.value),
                    };
                    self.stack.push(ExprWork::EnterCompScope {
                        range: comp.range(),
                        cell_policy: comp_cell_policy(&comp.generators),
                        first,
                        rest,
                        elts,
                    });
                    self.stack.push(ExprWork::Expr(&first.iter));
                }
            }
            Expr::Generator(comp) => {
                if let Some((first, rest)) = comp.generators.split_first() {
                    self.stack.push(ExprWork::EnterCompScope {
                        range: comp.range(),
                        cell_policy: CompClassCellPolicy::AlwaysCell,
                        first,
                        rest,
                        elts: CompElements::Single(&comp.elt),
                    });
                    self.stack.push(ExprWork::Expr(&first.iter));
                }
            }
            Expr::Named(named) => {
                self.stack.push(ExprWork::BindNamedTarget(&named.target));
                self.stack.push(ExprWork::Expr(&named.value));
            }
            Expr::Name(_)
            | Expr::Attribute(_)
            | Expr::Lambda(_)
            | Expr::StringLiteral(_)
            | Expr::BoolOp(_)
            | Expr::BinOp(_)
            | Expr::UnaryOp(_)
            | Expr::If(_)
            | Expr::Dict(_)
            | Expr::Set(_)
            | Expr::List(_)
            | Expr::Tuple(_)
            | Expr::Await(_)
            | Expr::Yield(_)
            | Expr::YieldFrom(_)
            | Expr::Compare(_)
            | Expr::Call(_)
            | Expr::FString(_)
            | Expr::TString(_)
            | Expr::Subscript(_)
            | Expr::Starred(_)
            | Expr::Slice(_)
            | Expr::BytesLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_)
            | Expr::EllipsisLiteral(_)
            | Expr::IpyEscapeCommand(_) => {}
        }
    }
}
