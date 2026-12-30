//! Iterative expression, comprehension, and parameter traversal helpers for `SemanticDriver`.

use super::super::types::IdentSlice;
use super::semantic_driver::SemanticDriver;
use super::semantic_expr_params;
use super::semantic_expr_queue::{
    CompClassCellPolicy, DeferredExpr, DeferredScopePolicy, ExprQueue, ExprWork, TargetBindingKind,
};
use super::semantic_types::{self, ArenaBindingKind, ArenaHandleError, ArenaScopeKind, OccSite};
use ruff_python_ast::{Arguments, Expr, NodeKind as RuffNodeKind, Parameters, PythonVersion};
use ruff_python_semantic::{BindingFlags, ScopeId, SemanticModelFlags};
use ruff_text_size::Ranged as _;
use ryo_language::Flag;

/// Saved stack depth marking where a nested iterative expression walk should stop draining.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct QueueBase(usize);

/// Cohesive iterative expression traversal pairing the active `SemanticDriver` with its worklist queue.
pub(super) struct ExprWalker<'ast, 'd, 'q, 's> {
    /// Active semantic driver receiving bindings, references, and scope regions.
    pub(super) driver: &'d mut SemanticDriver<'ast, 's>,
    /// Borrowed reusable LIFO worklist queue.
    pub(super) queue: &'q mut ExprQueue<'ast>,
}

impl<'ast> ExprWalker<'ast, '_, '_, '_> {
    /// Handle one popped `ExprWork::Expr` item.
    fn step_expr(&mut self, expr: &'ast Expr) -> Result<(), ArenaHandleError> {
        match expr {
            Expr::Name(name) => {
                let key = semantic_types::scoped_span(self.driver.origin, name.range());
                semantic_expr_params::visit_name_expr(self.driver, name, key)?;
            }
            Expr::Lambda(lam) => {
                let enclosing_scope = self.driver.arena.scope_id;
                self.queue
                    .stack
                    .push(ExprWork::FinishLambda(lam, enclosing_scope));
                if let Some(params) = &lam.parameters {
                    semantic_expr_params::push_param_defaults_and_annotations(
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
            Expr::StringLiteral(lit) => {
                semantic_expr_params::handle_string_literal(self.driver, lit)?;
            }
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
    fn run_to(&mut self, base: QueueBase) -> Result<(), ArenaHandleError> {
        let mut status = Ok(());
        while self.queue.stack.len() > base.0 {
            let Some(work) = self.queue.stack.pop() else {
                break;
            };
            let step = match work {
                ExprWork::Expr(expr) => self.step_expr(expr),
                ExprWork::Target(target, kind) => self.step_target(target, kind),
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
                    Ok(())
                }
                ExprWork::RestoreStringAnnPolicy(prev) => {
                    self.driver.string_ann_policy = prev;
                    Ok(())
                }
                ExprWork::RecordRegion(range, scope_id) => {
                    self.driver.record_scope_region(range, scope_id)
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
                    let prep = if eligible {
                        semantic_expr_params::needs_dunder_class_cell(
                            self.driver,
                            self.driver.arena.scope_id,
                        )
                        .and_then(|needed| {
                            if needed == Flag::Raised {
                                semantic_expr_params::push_dunder_class_cell(self.driver, range)?;
                                self.queue.stack.push(ExprWork::PopScope);
                            }
                            Ok(())
                        })
                    } else {
                        Ok(())
                    };
                    prep.and_then(|()| {
                        let gen_scope = self.driver.arena.push_scope(ArenaScopeKind::Generator)?;
                        self.queue.push_comp_body(gen_scope, first, rest, elts);
                        Ok(())
                    })
                }
                ExprWork::PopScope => self.driver.arena.pop_scope(),
                ExprWork::FinishLambda(lam, enclosing_scope) => {
                    semantic_expr_params::finish_lambda(self.driver, lam, enclosing_scope)
                }
                ExprWork::BindNamedTarget(target) => self.bind_named_target(target),
                ExprWork::Interp(elements) => {
                    self.queue.push_interp_elements(elements);
                    Ok(())
                }
            };
            if let Err(err) = step {
                status = Err(err);
                break;
            }
        }
        self.queue.stack.truncate(base.0);
        status
    }

    /// Iteratively visit an assignment/loop/with target expression.
    pub(super) fn visit_target(
        &mut self,
        root: &'ast Expr,
        kind: TargetBindingKind,
    ) -> Result<(), ArenaHandleError> {
        if let Expr::Name(name) = root {
            let scope = self.driver.arena.scope_id;
            return self.driver.bind_in_scope(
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
        let base = QueueBase(self.queue.stack.len());
        self.queue.stack.push(ExprWork::Target(root, kind));
        self.run_to(base)
    }

    /// Visit parameter defaults (eager) and annotations (eager or deferred under PEP 563 / `.pyi`).
    pub(super) fn visit_param_defaults_and_annotations(
        &mut self,
        params: &'ast Parameters,
        policy: DeferredScopePolicy,
        enclosing_scope: ScopeId,
    ) -> Result<(), ArenaHandleError> {
        let header_scope = self.driver.arena.scope_id;
        let base = QueueBase(self.queue.stack.len());
        semantic_expr_params::push_param_defaults_and_annotations(
            params,
            policy,
            header_scope,
            enclosing_scope,
            &mut self.queue.stack,
        );
        if self.queue.stack.len() == base.0 {
            return Ok(());
        }
        self.run_to(base)
    }

    /// Iteratively visit a type annotation expression eagerly or defer under PEP 563 / `.pyi`.
    pub(super) fn visit_annotation(
        &mut self,
        expr: &'ast Expr,
        policy: DeferredScopePolicy,
    ) -> Result<(), ArenaHandleError> {
        let base = QueueBase(self.queue.stack.len());
        self.queue.stack.push(ExprWork::Annotation(expr, policy));
        self.run_to(base)
    }

    /// Iteratively visit call or class arguments.
    pub(super) fn visit_arguments(
        &mut self,
        args: &'ast Arguments,
    ) -> Result<(), ArenaHandleError> {
        if args.args.is_empty() && args.keywords.is_empty() {
            return Ok(());
        }
        let base = QueueBase(self.queue.stack.len());
        self.queue.push_arguments(args);
        self.run_to(base)
    }

    /// Iteratively visit one Python expression with zero native-stack recursion.
    pub(super) fn visit_expr(&mut self, expr: &'ast Expr) -> Result<(), ArenaHandleError> {
        match expr {
            Expr::Name(name) => {
                let key = semantic_types::scoped_span(self.driver.origin, name.range());
                semantic_expr_params::visit_name_expr(self.driver, name, key)
            }
            Expr::StringLiteral(lit) => {
                semantic_expr_params::handle_string_literal(self.driver, lit)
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
                let base = QueueBase(self.queue.stack.len());
                self.queue.stack.push(ExprWork::Expr(expr));
                self.run_to(base)
            }
        }
    }
}
