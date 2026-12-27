//! Iterative expression, comprehension, and parameter traversal helpers for `SemanticDriver`.

mod params;
mod queue;

use super::super::types::IdentSlice;
use super::semantic_driver::SemanticDriver;
use super::semantic_types::{
    self, ArenaBindingKind, ArenaHandleError, ArenaScopeKind, DeferredExpr, DeferredScopePolicy,
    OccSite,
};
use ruff_python_ast::{
    Arguments, Comprehension, Expr, ExprLambda, InterpolatedStringElement,
    NodeKind as RuffNodeKind, Parameters, PythonVersion,
};
use ruff_python_semantic::{BindingFlags, ScopeId, SemanticModelFlags};
use ruff_text_size::{Ranged as _, TextRange};
use ryo_language::Flag;

pub(super) use self::params::{bind_parameters, bind_type_params};
pub(super) use self::queue::ExprQueue;

/// Element expression(s) evaluated inside a comprehension or generator scope.
#[derive(Clone, Copy)]
enum CompElements<'ast> {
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
    const fn into_binding_kind(self) -> ArenaBindingKind {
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
enum CompClassCellPolicy {
    /// Generator expression or async comprehension: always runs in its own function scope.
    AlwaysCell,
    /// Synchronous list/set/dict comprehension: separate scope on `< 3.12`, inlined on `>= 3.12`.
    PrePep709Only,
}

/// Explicit heap worklist item driving iterative expression, target, annotation, and comprehension traversal.
enum ExprWork<'ast> {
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

/// Cohesive iterative expression traversal pairing the active `SemanticDriver` with its worklist queue.
struct ExprWalker<'ast, 'd, 'q, 's> {
    /// Active semantic driver receiving bindings, references, and scope regions.
    driver: &'d mut SemanticDriver<'ast, 's>,
    /// Borrowed reusable LIFO worklist queue.
    queue: &'q mut ExprQueue<'ast>,
}

impl<'ast> ExprWalker<'ast, '_, '_, '_> {
    /// Handle one popped `ExprWork::Expr` item.
    fn step_expr(&mut self, expr: &'ast Expr) -> Result<(), ArenaHandleError> {
        match expr {
            Expr::Name(name) => {
                let key = semantic_types::scoped_span(self.driver.origin, name.range());
                params::visit_name_expr(self.driver, name, key)?;
            }
            Expr::Lambda(lam) => {
                let enclosing_scope = self.driver.arena.scope_id;
                self.queue
                    .stack
                    .push(ExprWork::FinishLambda(lam, enclosing_scope));
                if let Some(params) = &lam.parameters {
                    params::push_param_defaults_and_annotations(
                        params,
                        DeferredScopePolicy::Standard,
                        enclosing_scope,
                        enclosing_scope,
                        &mut self.queue.stack,
                    );
                }
            }
            Expr::ListComp(_)
            | Expr::SetComp(_)
            | Expr::DictComp(_)
            | Expr::Generator(_)
            | Expr::Named(_) => self.queue.push_scoped_expr(expr),
            Expr::StringLiteral(lit) => params::handle_string_literal(self.driver, lit),
            Expr::Attribute(_)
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
            | Expr::Slice(_) => self.queue.push_compound_expr(expr),
            Expr::BytesLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_)
            | Expr::EllipsisLiteral(_)
            | Expr::IpyEscapeCommand(_) => {}
        }
        Ok(())
    }

    /// Handle one popped `ExprWork::Target` item.
    fn step_target(
        &mut self,
        target: &'ast Expr,
        kind: TargetBindingKind,
    ) -> Result<(), ArenaHandleError> {
        match target {
            Expr::Name(name) => {
                let scope = self.driver.arena.scope_id;
                self.driver.bind_in_scope(
                    scope,
                    IdentSlice(name.id.as_str()),
                    name.range(),
                    kind.into_binding_kind(),
                    BindingFlags::empty(),
                    OccSite {
                        range: name.range(),
                        kind: RuffNodeKind::ExprName,
                    },
                )?;
            }
            Expr::Attribute(attr) => self.queue.stack.push(ExprWork::Expr(&attr.value)),
            Expr::Subscript(sub) => {
                self.queue.stack.push(ExprWork::Expr(&sub.slice));
                self.queue.stack.push(ExprWork::Expr(&sub.value));
            }
            Expr::Tuple(tup) => {
                self.queue
                    .stack
                    .extend(tup.elts.iter().rev().map(|elt| ExprWork::Target(elt, kind)));
            }
            Expr::List(list) => {
                self.queue.stack.extend(
                    list.elts
                        .iter()
                        .rev()
                        .map(|elt| ExprWork::Target(elt, kind)),
                );
            }
            Expr::Starred(starred) => {
                self.queue
                    .stack
                    .push(ExprWork::Target(&starred.value, kind));
            }
            Expr::BoolOp(_)
            | Expr::Named(_)
            | Expr::BinOp(_)
            | Expr::UnaryOp(_)
            | Expr::Lambda(_)
            | Expr::If(_)
            | Expr::Dict(_)
            | Expr::Set(_)
            | Expr::ListComp(_)
            | Expr::SetComp(_)
            | Expr::DictComp(_)
            | Expr::Generator(_)
            | Expr::Await(_)
            | Expr::Yield(_)
            | Expr::YieldFrom(_)
            | Expr::Compare(_)
            | Expr::Call(_)
            | Expr::FString(_)
            | Expr::TString(_)
            | Expr::StringLiteral(_)
            | Expr::BytesLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_)
            | Expr::EllipsisLiteral(_)
            | Expr::Slice(_)
            | Expr::IpyEscapeCommand(_) => self.queue.stack.push(ExprWork::Expr(target)),
        }
        Ok(())
    }

    /// Bind a walrus target (`Expr::Named`) in the nearest non-generator enclosing scope.
    fn bind_named_target(&mut self, target: &'ast Expr) -> Result<(), ArenaHandleError> {
        let mut target_scope = self.driver.arena.scope_id;
        for sid in self.driver.arena.ancestor_ids(self.driver.arena.scope_id) {
            if !matches!(
                self.driver.arena.scope_kind(sid)?,
                ArenaScopeKind::Generator | ArenaScopeKind::DunderClassCell
            ) {
                target_scope = sid;
                break;
            }
        }
        if let Expr::Name(name) = target {
            self.driver.bind_in_scope(
                target_scope,
                IdentSlice(name.id.as_str()),
                name.range(),
                ArenaBindingKind::NamedExprAssignment,
                BindingFlags::empty(),
                OccSite {
                    range: name.range(),
                    kind: RuffNodeKind::ExprName,
                },
            )?;
        }
        Ok(())
    }

    /// Drain the iterative [`ExprWork`] queue back down to `base`, truncating on early error.
    fn run_to(&mut self, base: usize) -> Result<(), ArenaHandleError> {
        let result = self.drain_to(base);
        self.queue.stack.truncate(base);
        result
    }

    /// Pop and execute [`ExprWork`] items down to `base` without any native-stack recursion.
    fn drain_to(&mut self, base: usize) -> Result<(), ArenaHandleError> {
        while self.queue.stack.len() > base {
            let Some(work) = self.queue.stack.pop() else {
                break;
            };
            match work {
                ExprWork::Expr(expr) => self.step_expr(expr)?,
                ExprWork::Target(target, kind) => self.step_target(target, kind)?,
                ExprWork::Annotation(expr, policy) => {
                    if self.driver.arena.future_annotations_or_stub() == Flag::Raised
                        && self.driver.arena.in_typing_only_annotation() == Flag::Lowered
                    {
                        self.driver.deferred_exprs.push(DeferredExpr {
                            expr,
                            snapshot: self.driver.arena.snapshot(),
                            origin: self.driver.origin,
                            extra_flags: SemanticModelFlags::TYPING_ONLY_ANNOTATION,
                            scope_policy: policy,
                        });
                    } else {
                        let prev = self.driver.string_ann_policy;
                        self.driver.string_ann_policy = policy;
                        self.queue
                            .stack
                            .push(ExprWork::RestoreStringAnnPolicy(prev));
                        self.queue.stack.push(ExprWork::Expr(expr));
                    }
                }
                ExprWork::RestoreStringAnnPolicy(prev) => self.driver.string_ann_policy = prev,
                ExprWork::RecordRegion(range, scope_id) => {
                    self.driver.record_scope_region(range, scope_id);
                }
                ExprWork::EnterCompScope {
                    range,
                    cell_policy,
                    first,
                    rest,
                    elts,
                } => {
                    let eligible = cell_policy == CompClassCellPolicy::AlwaysCell
                        || self.driver.arena.target_version < PythonVersion::PY312;
                    if eligible
                        && params::needs_dunder_class_cell(self.driver, self.driver.arena.scope_id)?
                            == Flag::Raised
                    {
                        params::push_dunder_class_cell(self.driver, range)?;
                        self.queue.stack.push(ExprWork::PopScope);
                    }
                    let gen_scope = self.driver.arena.push_scope(ArenaScopeKind::Generator);
                    self.queue.push_comp_body(gen_scope, first, rest, elts);
                }
                ExprWork::PopScope => self.driver.arena.pop_scope()?,
                ExprWork::FinishLambda(lam, enclosing_scope) => {
                    params::finish_lambda(self.driver, lam, enclosing_scope)?;
                }
                ExprWork::BindNamedTarget(target) => self.bind_named_target(target)?,
                ExprWork::Interp(elements) => self.queue.push_interp_elements(elements),
            }
        }
        Ok(())
    }
}

/// Iteratively visit an assignment/loop/with target expression.
pub(super) fn visit_target<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    queue: &mut ExprQueue<'ast>,
    root: &'ast Expr,
    kind: TargetBindingKind,
) -> Result<(), ArenaHandleError> {
    if let Expr::Name(name) = root {
        let scope = driver.arena.scope_id;
        return driver.bind_in_scope(
            scope,
            IdentSlice(name.id.as_str()),
            name.range(),
            kind.into_binding_kind(),
            BindingFlags::empty(),
            OccSite {
                range: name.range(),
                kind: RuffNodeKind::ExprName,
            },
        );
    }
    let base = queue.stack.len();
    queue.stack.push(ExprWork::Target(root, kind));
    let mut walker = ExprWalker { driver, queue };
    walker.run_to(base)
}

/// Visit parameter defaults (eager) and annotations (eager or deferred under PEP 563 / `.pyi`).
pub(super) fn visit_param_defaults_and_annotations<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    queue: &mut ExprQueue<'ast>,
    params: &'ast Parameters,
    policy: DeferredScopePolicy,
    enclosing_scope: ScopeId,
) -> Result<(), ArenaHandleError> {
    let header_scope = driver.arena.scope_id;
    let base = queue.stack.len();
    params::push_param_defaults_and_annotations(
        params,
        policy,
        header_scope,
        enclosing_scope,
        &mut queue.stack,
    );
    if queue.stack.len() == base {
        return Ok(());
    }
    let mut walker = ExprWalker { driver, queue };
    walker.run_to(base)
}

/// Iteratively visit a type annotation expression eagerly or defer under PEP 563 / `.pyi`.
pub(super) fn visit_annotation<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    queue: &mut ExprQueue<'ast>,
    expr: &'ast Expr,
    policy: DeferredScopePolicy,
) -> Result<(), ArenaHandleError> {
    let base = queue.stack.len();
    queue.stack.push(ExprWork::Annotation(expr, policy));
    let mut walker = ExprWalker { driver, queue };
    walker.run_to(base)
}

/// Iteratively visit call or class arguments.
pub(super) fn visit_arguments<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    queue: &mut ExprQueue<'ast>,
    args: &'ast Arguments,
) -> Result<(), ArenaHandleError> {
    if args.args.is_empty() && args.keywords.is_empty() {
        return Ok(());
    }
    let base = queue.stack.len();
    queue.push_arguments(args);
    let mut walker = ExprWalker { driver, queue };
    walker.run_to(base)
}

/// Iteratively visit one Python expression with zero native-stack recursion.
pub(super) fn visit_expr<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    queue: &mut ExprQueue<'ast>,
    expr: &'ast Expr,
) -> Result<(), ArenaHandleError> {
    match expr {
        Expr::Name(name) => {
            let key = semantic_types::scoped_span(driver.origin, name.range());
            params::visit_name_expr(driver, name, key)
        }
        Expr::StringLiteral(lit) => {
            params::handle_string_literal(driver, lit);
            Ok(())
        }
        Expr::BytesLiteral(_)
        | Expr::NumberLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::EllipsisLiteral(_)
        | Expr::IpyEscapeCommand(_) => Ok(()),
        Expr::Attribute(_)
        | Expr::BoolOp(_)
        | Expr::BinOp(_)
        | Expr::UnaryOp(_)
        | Expr::Lambda(_)
        | Expr::If(_)
        | Expr::Dict(_)
        | Expr::Set(_)
        | Expr::ListComp(_)
        | Expr::SetComp(_)
        | Expr::DictComp(_)
        | Expr::Generator(_)
        | Expr::Await(_)
        | Expr::Yield(_)
        | Expr::YieldFrom(_)
        | Expr::Compare(_)
        | Expr::Call(_)
        | Expr::FString(_)
        | Expr::TString(_)
        | Expr::Subscript(_)
        | Expr::Starred(_)
        | Expr::List(_)
        | Expr::Tuple(_)
        | Expr::Slice(_)
        | Expr::Named(_) => {
            let base = queue.stack.len();
            queue.stack.push(ExprWork::Expr(expr));
            let mut walker = ExprWalker { driver, queue };
            walker.run_to(base)
        }
    }
}
