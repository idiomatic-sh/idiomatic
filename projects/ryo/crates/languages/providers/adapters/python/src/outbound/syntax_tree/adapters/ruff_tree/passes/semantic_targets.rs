//! Deletion-target and match-pattern traversal helpers for `SemanticDriver`.

use super::super::types::IdentSlice;
use super::semantic_arena::OptIdent;
use super::semantic_driver::SemanticDriver;
use super::semantic_expr;
use super::semantic_types::{
    self, ArenaBindingKind, ArenaHandleError, DirectiveLookup, OccResolution, OccSite, OptBinding,
    QualPrefix, RecordedOcc,
};
use ruff_python_ast::{Expr, ExprName, Identifier, NodeKind as RuffNodeKind, Pattern};
use ruff_python_semantic::BindingFlags;
use ruff_text_size::Ranged as _;
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;

impl<'ast> SemanticDriver<'ast, '_> {
    /// Resolve and record deletion of a single `ExprName` target.
    fn visit_delete_name(&mut self, name: &'ast ExprName) -> Result<(), ArenaHandleError> {
        let scope = self.arena.scope_id;
        let ident = IdentSlice(name.id.as_str());
        let directive = self.directive_in_scope(scope, ident)?;
        let occ_res = match directive {
            DirectiveLookup::Global(OptBinding::Some(id)) | DirectiveLookup::Nonlocal(id) => {
                self.arena.add_ref_del(id)?;
                OccResolution::Binding(id)
            }
            DirectiveLookup::Global(OptBinding::None) => {
                if self.is_builtin(ident) == Flag::Raised {
                    OccResolution::Builtin
                } else {
                    OccResolution::ExternalGlobal
                }
            }
            DirectiveLookup::Local => {
                let before = self.arena.scope_get(scope, ident.0)?;
                if let OptBinding::Some(id) = before {
                    self.arena.add_ref_del(id)?;
                }
                match before {
                    OptBinding::Some(id) => {
                        let kind = self.arena.binding(id)?.kind;
                        if matches!(
                            kind,
                            ArenaBindingKind::Deletion
                                | ArenaBindingKind::UnboundException(OptBinding::None)
                        ) {
                            OccResolution::Unbound
                        } else {
                            OccResolution::Binding(id)
                        }
                    }
                    OptBinding::None => {
                        if self.is_builtin(ident) == Flag::Raised {
                            OccResolution::Builtin
                        } else {
                            OccResolution::Unbound
                        }
                    }
                }
            }
        };
        let del_bid = self.arena.push_binding(
            name.range(),
            ArenaBindingKind::Deletion,
            BindingFlags::DELETED,
            QualPrefix::NONE,
            OptIdent::None,
            OptIdent::None,
        );
        self.add_to_scope(scope, ident, del_bid)?;
        let occ_target = semantic_types::target(self.origin, name.range(), RuffNodeKind::ExprName);
        self.set_binding_node(del_bid, occ_target)?;
        self.put_occ(
            occ_target,
            RecordedOcc {
                resolution: occ_res,
                access: BindingAccess::ReadWrite,
                use_site_reads: Flag::Lowered,
                qual_eligible: Flag::Lowered,
            },
        );
        Ok(())
    }
}

/// Iteratively visit a `del` target expression.
pub(super) fn visit_delete_target<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    expr_queue: &mut semantic_expr::ExprQueue<'ast>,
    root: &'ast Expr,
) -> Result<(), ArenaHandleError> {
    if let Expr::Name(name) = root {
        return driver.visit_delete_name(name);
    }
    let mut stack = vec![root];
    while let Some(target) = stack.pop() {
        match target {
            Expr::Name(name) => driver.visit_delete_name(name)?,
            Expr::Attribute(attr) => semantic_expr::visit_expr(driver, expr_queue, &attr.value)?,
            Expr::Subscript(sub) => {
                semantic_expr::visit_expr(driver, expr_queue, &sub.value)?;
                semantic_expr::visit_expr(driver, expr_queue, &sub.slice)?;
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
            | Expr::IpyEscapeCommand(_) => semantic_expr::visit_expr(driver, expr_queue, target)?,
        }
    }
    Ok(())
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
pub(super) fn visit_pattern<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    expr_queue: &mut semantic_expr::ExprQueue<'ast>,
    root: &'ast Pattern,
) -> Result<(), ArenaHandleError> {
    let scope = driver.arena.scope_id;
    let mut stack = vec![PatternWork::Pat(root)];
    while let Some(work) = stack.pop() {
        match work {
            PatternWork::Expr(expr) => semantic_expr::visit_expr(driver, expr_queue, expr)?,
            PatternWork::Bind(name) => {
                driver.bind_in_scope(
                    scope,
                    IdentSlice(name.as_str()),
                    name.range(),
                    ArenaBindingKind::Assignment,
                    BindingFlags::empty(),
                    OccSite {
                        range: name.range(),
                        kind: RuffNodeKind::Identifier,
                    },
                )?;
            }
            PatternWork::Pat(pat) => match pat {
                Pattern::MatchValue(node) => {
                    semantic_expr::visit_expr(driver, expr_queue, &node.value)?;
                }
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
            },
        }
    }
    Ok(())
}
