//! Deletion-target and match-pattern traversal helpers for `SemanticDriver`.

use super::super::types::IdentSlice;
use super::semantic_driver::SemanticDriver;
use super::semantic_expr;
use super::semantic_types::{
    self, BindingIdx, DirectiveLookup, OccResolution, OptBinding, RecordedOcc,
};
use ruff_python_ast::{Expr, ExprContext, ExprName, Pattern};
use ruff_python_semantic::{BindingFlags, BindingKind};
use ruff_text_size::Ranged as _;
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;

/// Resolve and record deletion of a single `ExprName` target.
fn visit_delete_name<'ast>(driver: &mut SemanticDriver<'ast>, name: &'ast ExprName) {
    let scope = driver.semantic.scope_id;
    let ident = IdentSlice(name.id.as_str());
    let directive = driver.directive_in_scope(scope, ident);
    let occ_res = match directive {
        DirectiveLookup::Global(OptBinding::Some(id)) | DirectiveLookup::Nonlocal(id) => {
            driver
                .semantic
                .add_local_reference(id, ExprContext::Del, name.range());
            OccResolution::Binding(id)
        }
        DirectiveLookup::Global(OptBinding::None) => {
            if driver.is_builtin(ident) == Flag::Raised {
                OccResolution::Builtin
            } else {
                OccResolution::ExternalGlobal
            }
        }
        DirectiveLookup::Local => {
            let before = driver
                .semantic
                .scopes
                .get(scope)
                .and_then(|cur_scope| cur_scope.get(ident.0));
            driver.semantic.resolve_del(ident.0, name.range());
            match before {
                Some(id) => {
                    let kind = &driver.semantic.binding(id).kind;
                    if kind.is_builtin() {
                        OccResolution::Builtin
                    } else if matches!(
                        kind,
                        BindingKind::Deletion | BindingKind::UnboundException(None)
                    ) {
                        OccResolution::Unbound
                    } else {
                        OccResolution::Binding(id)
                    }
                }
                None => {
                    if driver.is_builtin(ident) == Flag::Raised {
                        OccResolution::Builtin
                    } else {
                        OccResolution::Unbound
                    }
                }
            }
        }
    };
    let del_bid = driver.semantic.push_binding(
        ident.0,
        name.range(),
        BindingKind::Deletion,
        BindingFlags::DELETED,
    );
    driver.add_to_scope(scope, ident, del_bid);
    let occ_key = semantic_types::scoped_span(driver.origin, name.range());
    let prev_bn = driver
        .binding_nodes
        .insert(BindingIdx::from(del_bid), occ_key);
    debug_assert!(
        prev_bn.is_none() || prev_bn.is_some(),
        "del binding node stored",
    );
    driver.put_occ(
        occ_key,
        RecordedOcc {
            resolution: occ_res,
            access: BindingAccess::ReadWrite,
            use_site_reads: Flag::Lowered,
        },
    );
}

/// Visit a `del` target expression.
pub(super) fn visit_delete_target<'ast>(driver: &mut SemanticDriver<'ast>, target: &'ast Expr) {
    driver.record_scope(target.range());
    match target {
        Expr::Name(name) => visit_delete_name(driver, name),
        Expr::Attribute(attr) => semantic_expr::visit_expr(driver, &attr.value),
        Expr::Subscript(sub) => {
            semantic_expr::visit_expr(driver, &sub.value);
            semantic_expr::visit_expr(driver, &sub.slice);
        }
        Expr::Tuple(tup) => {
            for elt in &tup.elts {
                visit_delete_target(driver, elt);
            }
        }
        Expr::List(list) => {
            for elt in &list.elts {
                visit_delete_target(driver, elt);
            }
        }
        Expr::Starred(starred) => visit_delete_target(driver, &starred.value),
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
        | Expr::IpyEscapeCommand(_) => semantic_expr::visit_expr(driver, target),
    }
}

/// Visit a structural `match` pattern.
pub(super) fn visit_pattern<'ast>(driver: &mut SemanticDriver<'ast>, pat: &'ast Pattern) {
    driver.record_scope(pat.range());
    let scope = driver.semantic.scope_id;
    match pat {
        Pattern::MatchValue(node) => semantic_expr::visit_expr(driver, &node.value),
        Pattern::MatchSingleton(_) => {}
        Pattern::MatchSequence(node) => {
            for item in &node.patterns {
                visit_pattern(driver, item);
            }
        }
        Pattern::MatchMapping(node) => {
            for key in &node.keys {
                semantic_expr::visit_expr(driver, key);
            }
            for item in &node.patterns {
                visit_pattern(driver, item);
            }
            if let Some(rest) = &node.rest {
                driver.bind_in_scope(
                    scope,
                    IdentSlice(rest.as_str()),
                    rest.range(),
                    BindingKind::Assignment,
                    BindingFlags::empty(),
                    rest.range(),
                );
            }
        }
        Pattern::MatchClass(node) => {
            semantic_expr::visit_expr(driver, &node.cls);
            for item in &node.arguments.patterns {
                visit_pattern(driver, item);
            }
            for kw in &node.arguments.keywords {
                visit_pattern(driver, &kw.pattern);
            }
        }
        Pattern::MatchStar(node) => {
            if let Some(name) = &node.name {
                driver.bind_in_scope(
                    scope,
                    IdentSlice(name.as_str()),
                    name.range(),
                    BindingKind::Assignment,
                    BindingFlags::empty(),
                    name.range(),
                );
            }
        }
        Pattern::MatchAs(node) => {
            if let Some(inner) = &node.pattern {
                visit_pattern(driver, inner);
            }
            if let Some(name) = &node.name {
                driver.bind_in_scope(
                    scope,
                    IdentSlice(name.as_str()),
                    name.range(),
                    BindingKind::Assignment,
                    BindingFlags::empty(),
                    name.range(),
                );
            }
        }
        Pattern::MatchOr(node) => {
            for item in &node.patterns {
                visit_pattern(driver, item);
            }
        }
    }
}
