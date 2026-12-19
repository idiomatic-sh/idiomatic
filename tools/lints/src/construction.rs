//! Compiler-resolved construction at composition boundaries.

use clippy_utils::{diagnostics::span_lint, get_parent_expr, is_in_test};
use rustc_hir::def::{CtorKind, DefKind, Res};
use rustc_hir::def_id::{DefId, LOCAL_CRATE, LocalDefId};
use rustc_hir::intravisit::FnKind;
use rustc_hir::{Body, Expr, ExprKind, FnDecl, PatKind};
use rustc_lint::{LateContext, LateLintPass};
use rustc_middle::ty::{self, Ty, TyCtxt};
use rustc_span::Span;

rustc_session::declare_lint! {
    pub COMPOSITION_CONSTRUCTION,
    Forbid,
    "composition wiring selects a concrete service or returns to a production builder"
}

pub(crate) struct Construction {
    macro_entries: Vec<LocalDefId>,
}
rustc_session::impl_lint_pass!(Construction => [COMPOSITION_CONSTRUCTION]);

impl Construction {
    pub(crate) fn new(tcx: TyCtxt<'_>) -> Self {
        if tcx
            .sess
            .opts
            .lint_cap
            .is_some_and(|level| !level.is_error())
            || tcx.sess.opts.lint_opts.iter().any(|(name, level)| {
                name.replace('-', "_") == COMPOSITION_CONSTRUCTION.name_lower()
                    && *level != rustc_session::lint::Level::Forbid
            })
        {
            tcx.sess
                .dcx()
                .err("composition checking requires an unweakened native lint level");
        }
        Self {
            macro_entries: tcx
                .resolutions(())
                .proc_macros
                .iter()
                .filter_map(|&registration| Self::macro_entry(tcx, registration))
                .collect(),
        }
    }

    // Registration comes from rustc, not a name, attribute spelling or crate label.
    // The macro spec requires an otherwise empty wrapper forwarding each argument.
    fn macro_entry(tcx: TyCtxt<'_>, registration: LocalDefId) -> Option<LocalDefId> {
        let body = tcx.hir_body_owned_by(registration);
        let ExprKind::Block(block, _) = body.value.kind else {
            return None;
        };
        if !block.stmts.is_empty() {
            return None;
        }
        let ExprKind::Call(callee, arguments) = block.expr?.kind else {
            return None;
        };
        let ExprKind::Path(ref path) = callee.kind else {
            return None;
        };
        let typeck = tcx.typeck(registration);
        let target = typeck.qpath_res(path, callee.hir_id).opt_def_id()?;
        let module = tcx.opt_parent(target)?;
        if !target.is_local()
            || tcx.def_kind(target) != DefKind::Fn
            || tcx.item_name(target) != tcx.item_name(registration.to_def_id())
            || tcx.def_kind(module) != DefKind::Mod
            || tcx.item_name(module).as_str() != "composition"
            || tcx.opt_parent(module) != tcx.opt_parent(registration.to_def_id())
        {
            return None;
        }
        Self::forwards_parameters(body, arguments, typeck).then(|| target.expect_local())
    }

    /// Match resolved locals in parameter order, including in expanded code.
    fn forwards_parameters<'tcx>(
        body: &Body<'tcx>,
        arguments: &[Expr<'tcx>],
        typeck: &ty::TypeckResults<'tcx>,
    ) -> bool {
        if arguments.len() != body.params.len() {
            return false;
        }
        arguments
            .iter()
            .zip(body.params)
            .all(|(argument, parameter)| {
                let PatKind::Binding(_, binding, _, None) = parameter.pat.kind else {
                    return false;
                };
                let ExprKind::Path(ref path) = argument.kind else {
                    return false;
                };
                matches!(typeck.qpath_res(path, argument.hir_id), Res::Local(id) if id == binding)
            })
    }

    fn macro_build<'tcx>(&self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) -> bool {
        // Do not collapse closure owners here: a callback inside the entry is not
        // itself the registered bootstrap. Function references are not calls either.
        let owner = cx.tcx.hir_enclosing_body_owner(expr.hir_id);
        if !self.macro_entries.contains(&owner) {
            return false;
        }
        let call = if matches!(expr.kind, ExprKind::Call(..)) {
            expr
        } else if let Some(parent) = get_parent_expr(cx, expr)
            && matches!(parent.kind, ExprKind::Call(callee, _) if callee.hir_id == expr.hir_id)
        {
            parent
        } else {
            return false;
        };
        let ExprKind::Call(callee, _) = call.kind else {
            return false;
        };
        let ExprKind::Path(ref path) = callee.kind else {
            return false;
        };
        cx.qpath_res(path, callee.hir_id)
            .opt_def_id()
            .is_some_and(|target| {
                target.is_local()
                    && Self::builder(cx.tcx, target)
                    && cx.tcx.opt_parent(target) == cx.tcx.opt_parent(owner.to_def_id())
            })
    }

    fn owner(tcx: TyCtxt<'_>, mut owner: LocalDefId) -> LocalDefId {
        while matches!(tcx.def_kind(owner), DefKind::Closure | DefKind::AnonConst) {
            owner = tcx.parent(owner.to_def_id()).expect_local();
        }
        owner
    }

    /// Only resource operations, command/entry modules and proc-macro bootstraps
    /// own edge composition. Other crate-local composition stays independent.
    fn in_composition(tcx: TyCtxt<'_>, mut owner: DefId) -> bool {
        loop {
            if tcx.def_kind(owner) == DefKind::Mod
                && tcx.item_name(owner).as_str() == "composition"
                && Self::root(tcx, owner)
            {
                return true;
            }
            let Some(parent) = tcx.opt_parent(owner) else {
                return false;
            };
            owner = parent;
        }
    }

    /// Legacy CLI crates (`cli` 0.13.0) whose `resources/<resource>/<op>/composition.rs`
    /// still use the `build`/`build_*`/`compose` pattern pending migration to adjacent
    /// `factory::new` modules. Every other crate fails closed and requires `factory::new`
    /// forwarding regardless of whether a `factory` module is present.
    fn legacy_build_compose_crate(tcx: TyCtxt<'_>) -> bool {
        matches!(
            tcx.crate_name(LOCAL_CRATE).as_str(),
            "asymptote_cli" | "tastemaker_cli"
        )
    }

    /// Identify an edge operation by its sibling command or entry module. A
    /// domain crate can own an unrelated resources tree at the same depth.
    fn resource_operation(tcx: TyCtxt<'_>, role: DefId) -> bool {
        let Some(operation) = tcx.opt_parent(role) else {
            return false;
        };
        let Some(resource) = tcx.opt_parent(operation) else {
            return false;
        };
        let Some(root) = tcx.opt_parent(resource) else {
            return false;
        };
        role.is_local()
            && [role, operation, resource, root]
                .iter()
                .all(|&id| tcx.def_kind(id) == DefKind::Mod)
            && tcx
                .opt_parent(root)
                .is_some_and(|parent| parent.is_crate_root())
            && tcx.item_name(root).as_str() == "resources"
            && tcx
                .hir_module_free_items(tcx.parent_module_from_def_id(role.expect_local()))
                .any(|item| {
                    let id = item.owner_id.to_def_id();
                    tcx.def_kind(id) == DefKind::Mod
                        && matches!(tcx.item_name(id).as_str(), "command" | "entry")
                })
    }

    /// Strict factory-backed edge operations: every resource operation outside the
    /// explicitly listed legacy `cli` 0.13.0 crates fails closed and requires
    /// `composition::build` to forward directly to `super::factory::new`.
    fn resource_root(tcx: TyCtxt<'_>, role: DefId) -> bool {
        Self::resource_operation(tcx, role) && !Self::legacy_build_compose_crate(tcx)
    }

    fn resource_operation_owner(tcx: TyCtxt<'_>, mut owner: DefId) -> Option<DefId> {
        while let Some(parent) = tcx.opt_parent(owner) {
            if tcx.def_kind(parent) == DefKind::Mod
                && tcx.item_name(parent).as_str() == "composition"
                && Self::resource_operation(tcx, parent)
            {
                return Some(parent);
            }
            owner = parent;
        }
        None
    }

    fn resource_owner(tcx: TyCtxt<'_>, mut owner: DefId) -> Option<DefId> {
        while let Some(parent) = tcx.opt_parent(owner) {
            if tcx.def_kind(parent) == DefKind::Mod
                && tcx.item_name(parent).as_str() == "composition"
                && Self::resource_root(tcx, parent)
            {
                return Some(parent);
            }
            owner = parent;
        }
        None
    }

    fn root(tcx: TyCtxt<'_>, composition: DefId) -> bool {
        if Self::resource_operation(tcx, composition)
            || tcx
                .crate_types()
                .contains(&rustc_session::config::CrateType::ProcMacro)
        {
            return true;
        }
        let mut owner = composition;
        while let Some(parent) = tcx.opt_parent(owner) {
            if tcx.def_kind(parent) == DefKind::Mod
                && matches!(
                    tcx.opt_item_name(parent)
                        .as_ref()
                        .map(rustc_span::Symbol::as_str),
                    Some("commands" | "entries")
                )
            {
                return true;
            }
            owner = parent;
        }
        false
    }

    fn builder(tcx: TyCtxt<'_>, owner: DefId) -> bool {
        if !matches!(tcx.def_kind(owner), DefKind::Fn | DefKind::AssocFn) {
            return false;
        }
        let name = tcx.item_name(owner);
        if let Some(module) = Self::resource_owner(tcx, owner) {
            return tcx.def_kind(owner) == DefKind::Fn
                && tcx.opt_parent(owner) == Some(module)
                && name.as_str() == "build";
        }
        name.as_str() == "build" || name.as_str().starts_with("build_")
    }

    fn definition_path(tcx: TyCtxt<'_>, mut id: DefId) -> Vec<String> {
        let mut segments = Vec::new();
        loop {
            if let Some(name) = tcx.def_key(id).disambiguated_data.data.get_opt_name() {
                segments.push(name.to_string());
            }
            let Some(parent) = tcx.opt_parent(id) else {
                break;
            };
            id = parent;
        }
        segments.push(tcx.crate_name(id.krate).to_string());
        segments.reverse();
        segments
    }

    fn provider_bootstrap(tcx: TyCtxt<'_>, owner: DefId) -> bool {
        if tcx.def_kind(owner) != DefKind::AssocFn || tcx.item_name(owner).as_str() != "construct" {
            return false;
        }
        let Some(trait_id) = tcx.trait_of_assoc(owner).or_else(|| {
            tcx.trait_item_of(owner)
                .and_then(|item| tcx.trait_of_assoc(item))
        }) else {
            return false;
        };
        tcx.crate_name(trait_id.krate).as_str() == "ryo_language"
            && Self::definition_path(tcx, trait_id)
                == ["ryo_language", "registration", "types", "ProviderFamily"]
    }

    fn implementation(tcx: TyCtxt<'_>, owner: DefId) -> bool {
        let segments = Self::definition_path(tcx, owner);
        segments
            .iter()
            .any(|name| matches!(name.as_str(), "adapters" | "use_case"))
    }

    fn selection(tcx: TyCtxt<'_>, owner: DefId) -> bool {
        let segments = Self::definition_path(tcx, owner);
        segments.iter().any(|name| name == "factory")
            || segments
                .windows(4)
                .any(|part| part[0] == "entries" && part[3] == "entry")
            || (Self::in_composition(tcx, owner) && Self::builder(tcx, owner))
    }

    fn checked_helper(tcx: TyCtxt<'_>, owner: DefId) -> bool {
        owner.is_local()
            && Self::in_composition(tcx, owner)
            && !Self::builder(tcx, owner)
            && (tcx.def_kind(owner) != DefKind::AssocFn || tcx.trait_of_assoc(owner).is_none())
    }

    /// Concrete use cases can live outside a module named use_case. Match
    /// their actual impls without treating a blanket impl as a selection of
    /// every type in the crate graph.
    fn use_case<'tcx>(tcx: TyCtxt<'tcx>, value: Ty<'tcx>) -> bool {
        matches!(value.kind(), ty::Adt(..))
            && tcx.all_traits_including_private().any(|id| {
                tcx.item_name(id).as_str().ends_with("UseCase")
                    && tcx.non_blanket_impls_for_ty(id, value).next().is_some()
            })
    }

    fn constructed<'tcx>(tcx: TyCtxt<'tcx>, value: Ty<'tcx>, resource: bool) -> bool {
        let is_port = |id| {
            let name = tcx.item_name(id);
            name.as_str().ends_with("Interface")
                || (resource
                    && (name.as_str().ends_with("ServicePort")
                        || name.as_str().ends_with("UseCase")))
        };
        match value.kind() {
            ty::Adt(definition, arguments) => {
                Self::implementation(tcx, definition.did())
                    || (resource && Self::use_case(tcx, value))
                    || arguments
                        .types()
                        .any(|inner| Self::constructed(tcx, inner, resource))
            }
            ty::Tuple(values) => values
                .iter()
                .any(|inner| Self::constructed(tcx, inner, resource)),
            ty::Alias(alias) if matches!(alias.kind, ty::Opaque { .. }) => tcx
                .explicit_item_bounds(alias.kind.def_id())
                .iter_instantiated_copied(tcx, alias.args)
                .map(|clause| clause.skip_norm_wip())
                .any(|(clause, _)| {
                    matches!(clause.kind().skip_binder(), ty::ClauseKind::Trait(predicate)
                    if is_port(predicate.def_id()))
                }),
            ty::Dynamic(predicates, _) => predicates.iter().any(|predicate| {
                matches!(predicate.skip_binder(), ty::ExistentialPredicate::Trait(trait_ref)
                    if is_port(trait_ref.def_id))
            }),
            // References and parameter values are dependencies, not owned construction.
            _ => false,
        }
    }

    /// Resolve aliases and function references to the actual operation owner.
    fn operation_target(tcx: TyCtxt<'_>, target: DefId) -> Option<DefId> {
        if !target.is_local() || tcx.def_kind(target) != DefKind::Fn {
            return None;
        }
        let role = tcx.opt_parent(target)?;
        if tcx.def_kind(role) != DefKind::Mod
            || !matches!(
                (
                    tcx.opt_item_name(role)?.as_str(),
                    tcx.item_name(target).as_str()
                ),
                ("factory", "new") | ("composition", "compose")
            )
            || !Self::resource_root(tcx, role)
        {
            return None;
        }
        tcx.opt_parent(role)
    }

    /// A build has one expression. Its callee must be the operation's own
    /// factory, and each argument must be the corresponding incoming binding.
    fn resource_forwarder<'tcx>(tcx: TyCtxt<'tcx>, owner: LocalDefId, body: &Body<'tcx>) -> bool {
        let ExprKind::Block(block, _) = body.value.kind else {
            return false;
        };
        let Some(Expr {
            kind: ExprKind::Call(callee, arguments),
            ..
        }) = block.expr
        else {
            return false;
        };
        let ExprKind::Path(ref path) = callee.kind else {
            return false;
        };
        let typeck = tcx.typeck(owner);
        let Some(target) = typeck.qpath_res(path, callee.hir_id).opt_def_id() else {
            return false;
        };
        block.stmts.is_empty()
            && !body.params.is_empty()
            && Self::operation_target(tcx, target)
                == Some(tcx.parent(tcx.parent(owner.to_def_id())))
            && tcx.item_name(target).as_str() == "new"
            && Self::forwards_parameters(body, arguments, typeck)
    }

    /// Builders are checked as a whole in check_fn. Everywhere else, even a
    /// reference to the operation constructor could escape as a callback.
    fn bypasses_resource_build(cx: &LateContext<'_>, expr: &Expr<'_>) -> bool {
        let ExprKind::Path(ref path) = expr.kind else {
            return false;
        };
        cx.qpath_res(path, expr.hir_id)
            .opt_def_id()
            .and_then(|target| Self::operation_target(cx.tcx, target))
            .is_some()
    }

    /// A connection accessor may clone an already selected handle. Require an
    /// exact field read from the receiver and a resolved Clone call with no setup.
    fn clones_field(tcx: TyCtxt<'_>, method: DefId) -> bool {
        let Some(local) = method.as_local() else {
            return false;
        };
        let Some(body) = tcx.hir_maybe_body_owned_by(local) else {
            return false;
        };
        let [receiver] = body.params else {
            return false;
        };
        let PatKind::Binding(_, binding, _, None) = receiver.pat.kind else {
            return false;
        };
        let ExprKind::Block(block, _) = body.value.kind else {
            return false;
        };
        let Some(tail) = block.expr else {
            return false;
        };
        let ExprKind::MethodCall(_, field, [], _) = tail.kind else {
            return false;
        };
        let ExprKind::Field(base, _) = field.kind else {
            return false;
        };
        let ExprKind::Path(ref path) = base.kind else {
            return false;
        };
        let typeck = tcx.typeck(local);
        block.stmts.is_empty()
            && matches!(typeck.qpath_res(path, base.hir_id), Res::Local(id) if id == binding)
            && typeck
                .type_dependent_def_id(tail.hir_id)
                .and_then(|id| tcx.trait_of_assoc(id))
                .is_some_and(|parent| Some(parent) == tcx.lang_items().clone_trait())
    }

    /// An opaque use case can hide an otherwise ordinary constructor in a helper.
    /// Inspect its returned expression without treating pure local helpers as selectors.
    fn returns_port(tcx: TyCtxt<'_>, owner: DefId, expr: &Expr<'_>) -> bool {
        if !matches!(tcx.def_kind(owner), DefKind::Fn | DefKind::AssocFn) {
            return false;
        }
        let body = tcx.hir_body_owned_by(owner.expect_local());
        let ExprKind::Block(block, _) = body.value.kind else {
            return false;
        };
        block.expr.is_some_and(|tail| tail.hir_id == expr.hir_id)
            && Self::constructed(
                tcx,
                tcx.fn_sig(owner)
                    .instantiate_identity()
                    .skip_binder()
                    .output(),
                true,
            )
    }

    fn default(tcx: TyCtxt<'_>, id: DefId) -> bool {
        Self::definition_path(tcx, id) == ["core", "default", "Default", "default"]
            || tcx.trait_of_assoc(id).is_some_and(|item| {
                Self::definition_path(tcx, item) == ["core", "default", "Default"]
            })
    }
}

impl<'tcx> LateLintPass<'tcx> for Construction {
    fn check_fn(
        &mut self,
        cx: &LateContext<'tcx>,
        _: FnKind<'tcx>,
        _: &'tcx FnDecl<'tcx>,
        body: &Body<'tcx>,
        span: Span,
        owner: LocalDefId,
    ) {
        let id = owner.to_def_id();
        if cx.tcx.def_kind(id) == DefKind::Fn
            && cx.tcx.item_name(id).as_str() == "build"
            && Self::resource_owner(cx.tcx, id).is_some()
            && Self::builder(cx.tcx, id)
            && !Self::resource_forwarder(cx.tcx, owner, body)
        {
            span_lint(
                cx,
                COMPOSITION_CONSTRUCTION,
                span,
                "forward the incoming arguments directly to the adjacent operation factory::new",
            );
        }
    }

    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        let owner = Self::owner(cx.tcx, expr.hir_id.owner.def_id).to_def_id();
        if Self::bypasses_resource_build(cx, expr) {
            if (cx.tcx.sess.opts.test && is_in_test(cx.tcx, expr.hir_id))
                || (Self::resource_owner(cx.tcx, owner).is_some() && Self::builder(cx.tcx, owner))
            {
                return;
            }
            span_lint(
                cx,
                COMPOSITION_CONSTRUCTION,
                expr.span,
                "call the operation's composition::build from the edge factory",
            );
            return;
        }
        if !Self::in_composition(cx.tcx, owner)
            || Self::builder(cx.tcx, owner)
            || Self::provider_bootstrap(cx.tcx, owner)
            || self.macro_build(cx, expr)
        {
            return;
        }
        let resource = Self::resource_operation_owner(cx.tcx, owner).is_some();
        if resource && cx.tcx.sess.opts.test && is_in_test(cx.tcx, expr.hir_id) {
            return;
        }
        let rejected = match expr.kind {
            ExprKind::Path(ref path) => {
                cx.qpath_res(path, expr.hir_id)
                    .opt_def_id()
                    .is_some_and(|id| {
                        let default_reference = Self::default(cx.tcx, id)
                            && matches!(cx.typeck_results().expr_ty(expr).kind(), ty::FnDef(definition, arguments)
                                if Self::constructed(cx.tcx, cx.tcx.fn_sig(*definition).instantiate(cx.tcx, arguments).skip_binder().output(), resource));
                        Self::selection(cx.tcx, id)
                            || default_reference
                            || (resource && matches!(cx.tcx.def_kind(id), DefKind::Ctor(_, CtorKind::Const))
                                && Self::use_case(cx.tcx, cx.typeck_results().expr_ty(expr)))
                            || (matches!(
                                cx.tcx.def_kind(id),
                                DefKind::Fn | DefKind::AssocFn | DefKind::Ctor(..)
                            ) && (Self::implementation(cx.tcx, id)
                                || (matches!(cx.tcx.def_kind(id), DefKind::Fn | DefKind::AssocFn | DefKind::Ctor(_, CtorKind::Fn))
                                    && !Self::checked_helper(cx.tcx, id) && !matches!(
                                    cx.tcx.crate_name(id.krate).as_str(),
                                    "core" | "alloc" | "std"
                                ) && Self::constructed(
                                    cx.tcx,
                                    cx.tcx
                                        .fn_sig(id)
                                        .instantiate_identity()
                                        .skip_binder()
                                        .output(),
                                    resource,
                                ))))
                    })
            }
            // Inspect a resolved constructor call, never a supplied closure/function pointer.
            // Pure container wrapping/cloning does not select the dependency it receives.
            ExprKind::Call(callee, _) => {
                if let ExprKind::Path(ref path) = callee.kind {
                    cx.qpath_res(path, callee.hir_id)
                        .opt_def_id()
                        .is_some_and(|id| {
                            let default = Self::default(cx.tcx, id);
                            let crate_name = cx.tcx.crate_name(id.krate);
                            let owned_call = !Self::checked_helper(cx.tcx, id)
                                && !matches!(crate_name.as_str(), "core" | "alloc" | "std");
                            // Tuple wrappers carry a value already checked as a child expression.
                            let wrapper = resource && matches!(cx.tcx.def_kind(id), DefKind::Ctor(..))
                                && !Self::implementation(cx.tcx, id)
                                && !Self::use_case(cx.tcx, cx.typeck_results().expr_ty(expr));
                            (default || (owned_call && !wrapper))
                                && (Self::constructed(cx.tcx, cx.typeck_results().expr_ty(expr), resource)
                                    || (resource && Self::returns_port(cx.tcx, owner, expr)))
                        })
                } else {
                    false
                }
            }
            ExprKind::Struct(..) if resource => {
                // Inspect the constructor itself. Each field expression is visited separately.
                matches!(cx.typeck_results().expr_ty(expr).kind(), ty::Adt(def, _) if Self::implementation(cx.tcx, def.did())
                    || cx.tcx.item_name(def.did()).as_str().ends_with("Service")
                    || Self::use_case(cx.tcx, cx.typeck_results().expr_ty(expr)))
            }
            ExprKind::Struct(..) => Self::constructed(cx.tcx, cx.typeck_results().expr_ty(expr), resource),
            ExprKind::MethodCall(..) => cx
                .typeck_results()
                .type_dependent_def_id(expr.hir_id)
                .is_some_and(|id| {
                    Self::selection(cx.tcx, id)
                        || (resource
                            && !Self::checked_helper(cx.tcx, id)
                            && !matches!(cx.tcx.crate_name(id.krate).as_str(), "core" | "alloc" | "std")
                            && Self::constructed(cx.tcx, cx.typeck_results().expr_ty(expr), resource)
                            && !Self::clones_field(cx.tcx, id))
                }),
            _ => false,
        };
        if rejected {
            span_lint(
                cx,
                COMPOSITION_CONSTRUCTION,
                expr.span,
                "composition must use supplied dependencies and service constructors; production selection belongs in build",
            );
        }
    }
}
