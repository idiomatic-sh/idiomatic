//! Iterative expression worklist queue types, deferred records, and operations for `semantic_expr`.

use super::super::types::{AnnotationOrigin, IdentSlice};
use super::semantic_types::{ArenaBindingKind, ArenaSnapshot, OccIdx, OptBinding};
use ruff_python_ast::{
    Arguments, Comprehension, Expr, ExprLambda, FStringPartRef, InterpolatedStringElement, Stmt,
};
use ruff_python_semantic::{ScopeId, SemanticModelFlags};
use ruff_text_size::{Ranged as _, TextRange};
use ryo_language::Offset;

/// Deferred function body or lambda body queued for post-scope resolution.
pub(super) enum DeferredBody<'ast> {
    /// Deferred `def` / `async def` statement body.
    Function {
        /// Function body statements.
        body: &'ast [Stmt],
        /// Captured arena state at function scope entry.
        snapshot: ArenaSnapshot,
        /// Owning AST origin.
        origin: AnnotationOrigin,
    },
    /// Deferred `lambda` expression body.
    Lambda {
        /// Lambda body expression.
        body: &'ast Expr,
        /// Captured arena state at lambda scope entry.
        snapshot: ArenaSnapshot,
        /// Owning AST origin.
        origin: AnnotationOrigin,
    },
}

/// Scope-lookup policy for deferred PEP 563 / `.pyi` annotations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DeferredScopePolicy {
    /// Standard Python LEGB lookup.
    Standard,
    /// Deferred method annotation inside a class: prefer enclosing non-class user bindings over class-body bindings.
    MethodSkipClass,
}

/// Deferred expression (PEP 563 / `.pyi` annotation, PEP 484 stringized annotation, or PEP 695 RHS).
pub(super) struct DeferredExpr<'ast> {
    /// Expression AST to visit after enclosing declarations complete.
    pub(super) expr: &'ast Expr,
    /// Captured arena snapshot at the annotation/alias site.
    pub(super) snapshot: ArenaSnapshot,
    /// Owning AST origin (main file or parsed stringized annotation sub-AST).
    pub(super) origin: AnnotationOrigin,
    /// Semantic flags to activate while visiting this deferred expression.
    pub(super) extra_flags: SemanticModelFlags,
    /// Scope-lookup policy for this deferred expression.
    pub(super) scope_policy: DeferredScopePolicy,
}

/// Read recorded inside a function/lambda before local bindings finish, for `CPython` local hoisting.
pub(super) struct FunctionRead<'ast> {
    /// Index into `SemanticScratch::occurrences` for this read `ExprName`.
    pub(super) occ_idx: OccIdx,
    /// Byte start offset of this read `ExprName`.
    pub(super) occ_start: Offset,
    /// Identifier text.
    pub(super) name: IdentSlice<'ast>,
    /// Previous outer `BindingId` whose read count must be subtracted if hoisted locally.
    pub(super) prev_outer: OptBinding,
}

/// Element expression(s) evaluated inside a comprehension or generator scope.
#[derive(Clone, Copy)]
pub(super) enum CompElements<'ast> {
    /// Single element expression (`[elt ...]`, `{elt ...}`, `(elt ...)`).
    Single(&'ast Expr),
    /// Dictionary comprehension with both key and value expressions.
    DictKeyValue(&'ast Expr, &'ast Expr),
    /// Dictionary comprehension with value expression only.
    DictValueOnly(&'ast Expr),
}

/// Copyable subset of [`ArenaBindingKind`] used by assignment, loop, with-item, and annotation targets.
#[derive(Clone, Copy)]
pub(super) enum TargetBindingKind {
    /// Ordinary assignment target (`x = ...`, `x += ...`, `x: T = ...`).
    Assignment,
    /// `for` loop or comprehension target variable.
    LoopVar,
    /// `with ... as target` variable.
    WithItemVar,
    /// Value-less annotation target (`x: T`).
    Annotation,
}

impl TargetBindingKind {
    /// Convert into the corresponding [`ArenaBindingKind`].
    pub(super) const fn into_binding_kind(self) -> ArenaBindingKind {
        match self {
            Self::Assignment => ArenaBindingKind::Assignment,
            Self::LoopVar => ArenaBindingKind::LoopVar,
            Self::WithItemVar => ArenaBindingKind::WithItemVar,
            Self::Annotation => ArenaBindingKind::Annotation,
        }
    }
}

/// Whether a comprehension creates a separate function scope (and thus captures `__class__`
/// when directly inside a class body) or is inlined under PEP 709 (Python 3.12+).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CompClassCellPolicy {
    /// Generator expression or async comprehension: always runs in its own function scope.
    AlwaysCell,
    /// Synchronous list/set/dict comprehension: separate scope on `< 3.12`, inlined on `>= 3.12`.
    PrePep709Only,
}

/// Explicit heap worklist item driving iterative expression, target, annotation, and comprehension traversal.
pub(super) enum ExprWork<'ast> {
    /// Visit one expression in value/load context.
    Expr(&'ast Expr),
    /// Visit one assignment/loop/with/annotation target expression.
    Target(&'ast Expr, TargetBindingKind),
    /// Visit one annotation expression (eagerly or deferred under PEP 563 / `.pyi`).
    Annotation(&'ast Expr, DeferredScopePolicy),
    /// Restore `driver.string_ann_policy` after finishing an eager annotation expression.
    RestoreStringAnnPolicy(DeferredScopePolicy),
    /// Record one scope-span region in the active AST origin.
    RecordRegion(TextRange, ScopeId),
    /// Push a `Generator` scope (with optional `DunderClassCell` when inside a class body)
    /// after `first.iter` finishes, then visit remaining clauses and elements.
    EnterCompScope {
        /// Full source span of the comprehension/generator expression.
        range: TextRange,
        /// Whether this comprehension receives an implicit `__class__` cell inside a class body.
        cell_policy: CompClassCellPolicy,
        /// First comprehension clause (`iter` already visited in enclosing scope).
        first: &'ast Comprehension,
        /// Trailing comprehension clauses evaluated inside the `Generator` scope.
        rest: &'ast [Comprehension],
        /// Element expression(s) evaluated inside the `Generator` scope.
        elts: CompElements<'ast>,
    },
    /// Pop the active lexical scope on comprehension exit.
    PopScope,
    /// Finish binding a `lambda`'s parameters and queuing its deferred body after defaults finish.
    FinishLambda(&'ast ExprLambda, ScopeId),
    /// Bind a walrus target (`x := value`) after its RHS expression finishes.
    BindNamedTarget(&'ast Expr),
    /// Visit interpolated f-string / t-string elements and nested format specs iteratively.
    Interp(&'ast [InterpolatedStringElement]),
}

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
    /// Construct an empty reusable worklist queue without upfront allocation.
    pub(super) const fn new() -> Self {
        Self { stack: Vec::new() }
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
