//! Require production code to handle the error branch of a resolved Result.

use clippy_utils::{diagnostics::span_lint, is_in_test_function};
use rustc_hir::attrs::{CfgEntry, CrateType};
use rustc_hir::{Expr, ExprKind, Node, find_attr};
use rustc_lint::{LateContext, LateLintPass};
use rustc_middle::ty::{self, TyCtxt};
use rustc_span::{FileName, sym};

rustc_session::declare_lint! {
    pub RESULT_SWALLOW,
    Forbid,
    "a production Result discards its error or substitutes a default"
}

pub(crate) struct ResultSwallow {
    production: bool,
}

rustc_session::impl_lint_pass!(ResultSwallow => [RESULT_SWALLOW]);

impl ResultSwallow {
    pub(crate) fn new(tcx: TyCtxt<'_>) -> Self {
        if tcx
            .sess
            .opts
            .lint_cap
            .is_some_and(|level| !level.is_error())
            || tcx.sess.opts.lint_opts.iter().any(|(name, level)| {
                name.replace('-', "_") == RESULT_SWALLOW.name_lower()
                    && *level != rustc_session::lint::Level::Forbid
            })
        {
            tcx.sess
                .dcx()
                .err("Result checking requires an unweakened native lint level");
        }
        // Cargo also builds integration tests, benches and their development
        // dependencies under --all-targets. Unit-test builds share production
        // bodies, so they still need the per-item test check below.
        let root = tcx
            .sess
            .source_map()
            .span_to_filename(tcx.hir_root_module().spans.inner_span);
        let Some(package) = std::env::var_os("CARGO_MANIFEST_DIR") else {
            return Self { production: true };
        };
        // --test makes the effective crate type executable even for an explicit
        // library. Cargo also passes --cfg test for harness-free benchmarks.
        let harness = if tcx.crate_types() == [CrateType::Executable]
            && tcx
                .sess
                .opts
                .crate_types
                .iter()
                .all(|ty| *ty == CrateType::Executable)
            && (tcx.sess.opts.test || tcx.sess.config.contains(&(sym::test, None)))
            && let FileName::Real(file) = root
            && let Some(path) = file.into_local_path()
            && let Ok(path) = std::path::absolute(path)
            && let Ok(relative) = path.strip_prefix(package)
        {
            relative.starts_with("tests") || relative.starts_with("benches")
        } else {
            false
        };
        Self {
            production: !harness && std::env::var_os("CARGO_PRIMARY_PACKAGE").is_some(),
        }
    }
}

// A negation swaps any/all and reverses the polarity of each leaf.
fn test_only(cfg: &CfgEntry, negated: bool) -> bool {
    match cfg {
        CfgEntry::NameValue {
            name: sym::test, ..
        } => !negated,
        CfgEntry::NameValue {
            name: sym::feature,
            value: Some(feature),
            ..
        } => !negated && feature.as_str() == "fixtures",
        CfgEntry::Not(inner, _) => test_only(inner, !negated),
        CfgEntry::Any(items, _) | CfgEntry::All(items, _) => {
            if matches!(cfg, CfgEntry::Any(..)) != negated {
                items.iter().all(|item| test_only(item, negated))
            } else {
                items.iter().any(|item| test_only(item, negated))
            }
        }
        _ => false,
    }
}

// Rust has no portable From for these pointer-width conversions. Check
// the actual trait and widths, never the spelling of the source expression.
fn lossless_size(cx: &LateContext<'_>, receiver: &Expr<'_>) -> bool {
    let ExprKind::Call(callee, [value]) = receiver.kind else {
        return false;
    };
    let typeck = cx.typeck_results();
    let ty::FnDef(method, _) = *typeck.expr_ty(callee).kind() else {
        return false;
    };
    if !cx
        .tcx
        .trait_of_assoc(method)
        .is_some_and(|id| cx.tcx.is_diagnostic_item(sym::TryFrom, id))
    {
        return false;
    }
    let ty::Adt(_, args) = typeck.expr_ty(receiver).kind() else {
        return false;
    };
    let width = cx.tcx.data_layout.pointer_size().bits();
    let types = &cx.tcx.types;
    let from = typeck.expr_ty(value);
    let to = args.type_at(0);
    (from == types.u32 && to == types.usize && width >= 32)
        || (from == types.usize && to == types.u64 && width <= 64)
        || (from == types.u64 && to == types.usize && width >= 64)
}

impl<'tcx> LateLintPass<'tcx> for ResultSwallow {
    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        if !self.production {
            return;
        }
        let typeck = cx.typeck_results();
        let (method, receiver, arguments, span) = match expr.kind {
            ExprKind::MethodCall(segment, receiver, arguments, _) => {
                let Some(method) = typeck.type_dependent_def_id(expr.hir_id) else {
                    return;
                };
                (method, Some(receiver), arguments, segment.ident.span)
            }
            ExprKind::Call(callee, [receiver, arguments @ ..]) => {
                let ty::FnDef(method, _) = *typeck.expr_ty(callee).kind() else {
                    return;
                };
                (method, Some(receiver), arguments, callee.span)
            }
            ExprKind::Path(ref path) => {
                // Direct calls need their arguments for the exemptions below.
                if let Some((_, Node::Expr(parent))) = cx.tcx.hir_parent_iter(expr.hir_id).next()
                    && let ExprKind::Call(callee, _) = parent.kind
                    && callee.hir_id == expr.hir_id
                {
                    return;
                }
                let Some(method) = cx.qpath_res(path, expr.hir_id).opt_def_id() else {
                    return;
                };
                (method, None, &[][..], expr.span)
            }
            _ => return,
        };
        // Match the inherent impl, including aliases and function items before
        // coercion to a function pointer. Trait methods have a different owner.
        let Some(result) = cx.tcx.get_diagnostic_item(sym::Result) else {
            return;
        };
        let Some(owner) = cx.tcx.inherent_impl_of_assoc(method) else {
            return;
        };
        if !cx.tcx.inherent_impls(result).contains(&owner) {
            return;
        }
        let name = cx.tcx.item_name(method);
        let problem = match name.as_str() {
            "ok" => "discards the error",
            "unwrap_or" | "unwrap_or_else" | "unwrap_or_default" => {
                "replaces an error with a value"
            }
            _ => return,
        };
        if name.as_str() == "unwrap_or" && receiver.is_some_and(|value| lossless_size(cx, value)) {
            return;
        }
        if (cx.tcx.sess.opts.test && is_in_test_function(cx.tcx, expr.hir_id))
            || cx.tcx.hir_parent_id_iter(expr.hir_id).any(|id| {
                find_attr!(cx.tcx, id, CfgTrace(cfgs) if cfgs.iter().any(|(cfg, span)| {
                    // A direct cfg spans the whole #[...]. A cfg_attr expansion
                    // spans only the inner cfg(...) and may omit that gate.
                    test_only(cfg, false) && cx.tcx.sess.source_map().span_to_snippet(*span)
                        .is_ok_and(|source| source.starts_with('#'))
                }))
            })
        {
            return;
        }
        // The recovered guard comes from the error itself.
        if name.as_str() == "unwrap_or_else"
            && let [handler] = arguments
            && let ty::FnDef(function, _) = *typeck.expr_ty(handler).kind()
            && !function.is_local()
            && cx.tcx.crate_name(function.krate) == sym::std
            && cx.tcx.item_name(function).as_str() == "into_inner"
            && let Some(owner) = cx.tcx.inherent_impl_of_assoc(function)
            && let Some(receiver) = receiver
            && let ty::Adt(_, args) = typeck.expr_ty_adjusted(receiver).kind()
            && let ty::Adt(error, _) = args.type_at(1).kind()
            && cx.tcx.inherent_impls(error.did()).contains(&owner)
            && cx.tcx.item_name(error.did()).as_str() == "PoisonError"
        {
            return;
        }
        span_lint(
            cx,
            RESULT_SWALLOW,
            span,
            format!("Result::{name} {problem}. Propagate with `?` or match the error explicitly"),
        );
    }
}
