//! Deletion-target and match-pattern traversal helpers for `SemanticDriver`.

use super::super::types::IdentSlice;
use super::semantic_driver::SemanticDriver;
use super::semantic_expr;
use super::semantic_types::{
    self, DirectiveLookup, OccResolution, OccSite, OptBinding, RecordedOcc,
};
use ruff_python_ast::{Expr, ExprContext, ExprName, Identifier, NodeKind as RuffNodeKind, Pattern};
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
    let occ_target = semantic_types::target(driver.origin, name.range(), RuffNodeKind::ExprName);
    driver.set_binding_node(del_bid, occ_target);
    driver.put_occ(
        occ_target,
        RecordedOcc {
            resolution: occ_res,
            access: BindingAccess::ReadWrite,
            use_site_reads: Flag::Lowered,
            qual_eligible: Flag::Lowered,
        },
    );
}

/// Iteratively visit a `del` target expression.
pub(super) fn visit_delete_target<'ast>(driver: &mut SemanticDriver<'ast>, root: &'ast Expr) {
    let mut stack = vec![root];
    while let Some(target) = stack.pop() {
        driver.record_scope(target.range());
        match target {
            Expr::Name(name) => visit_delete_name(driver, name),
            Expr::Attribute(attr) => semantic_expr::visit_expr(driver, &attr.value),
            Expr::Subscript(sub) => {
                semantic_expr::visit_expr(driver, &sub.value);
                semantic_expr::visit_expr(driver, &sub.slice);
            }
            Expr::Tuple(tup) => stack.extend(tup.elts.iter().rev()),
            Expr::List(list) => stack.extend(list.elts.iter().rev()),
            Expr::Starred(starred) => stack.push(&starred.value),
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
}

/// Worklist item for iterative structural `match` pattern traversal.
enum PatternWork<'ast> {
    /// Traverse a nested match pattern.
    Pat(&'ast Pattern),
    /// Visit a mapping key or value expression.
    Expr(&'ast Expr),
    /// Bind a captured pattern identifier (`as name`, `*name`, `**rest`).
    Bind(&'ast Identifier),
}

/// Iteratively visit a structural `match` pattern.
pub(super) fn visit_pattern<'ast>(driver: &mut SemanticDriver<'ast>, root: &'ast Pattern) {
    let scope = driver.semantic.scope_id;
    let mut stack = vec![PatternWork::Pat(root)];
    while let Some(work) = stack.pop() {
        match work {
            PatternWork::Expr(expr) => semantic_expr::visit_expr(driver, expr),
            PatternWork::Bind(name) => {
                driver.bind_in_scope(
                    scope,
                    IdentSlice(name.as_str()),
                    name.range(),
                    BindingKind::Assignment,
                    BindingFlags::empty(),
                    OccSite {
                        range: name.range(),
                        kind: RuffNodeKind::Identifier,
                    },
                );
            }
            PatternWork::Pat(pat) => {
                driver.record_scope(pat.range());
                match pat {
                    Pattern::MatchValue(node) => semantic_expr::visit_expr(driver, &node.value),
                    Pattern::MatchSingleton(_) => {}
                    Pattern::MatchSequence(node) => {
                        stack.extend(node.patterns.iter().rev().map(PatternWork::Pat));
                    }
                    Pattern::MatchMapping(node) => {
                        if let Some(rest) = &node.rest {
                            stack.push(PatternWork::Bind(rest));
                        }
                        stack.extend(node.patterns.iter().rev().map(PatternWork::Pat));
                        stack.extend(node.keys.iter().rev().map(PatternWork::Expr));
                    }
                    Pattern::MatchClass(node) => {
                        stack.extend(
                            node.arguments
                                .keywords
                                .iter()
                                .rev()
                                .map(|kw| PatternWork::Pat(&kw.pattern)),
                        );
                        stack.extend(node.arguments.patterns.iter().rev().map(PatternWork::Pat));
                        stack.push(PatternWork::Expr(&node.cls));
                    }
                    Pattern::MatchStar(node) => {
                        if let Some(name) = &node.name {
                            stack.push(PatternWork::Bind(name));
                        }
                    }
                    Pattern::MatchAs(node) => {
                        if let Some(name) = &node.name {
                            stack.push(PatternWork::Bind(name));
                        }
                        if let Some(inner) = &node.pattern {
                            stack.push(PatternWork::Pat(inner));
                        }
                    }
                    Pattern::MatchOr(node) => {
                        stack.extend(node.patterns.iter().rev().map(PatternWork::Pat));
                    }
                }
            }
        }
    }
}
