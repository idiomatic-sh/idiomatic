//! Python LEGB name-load, symbol-lookup, `nonlocal`, and submodule-alias resolution over [`SemanticArena`].

use super::super::super::types::IdentSlice;
use super::super::semantic_types::{
    ArenaBindingKind, ArenaHandleError, ArenaScopeKind, OptBinding, OptScopeId,
};
use super::{GlobalDecl, OptIdent, SemanticArena};
use ruff_python_ast::{ExceptHandler, ExprName, Stmt};
use ruff_python_semantic::{BindingId, ScopeId};
use ruff_text_size::Ranged as _;
use ryo_language::Flag;

impl<'ast> SemanticArena<'ast, '_> {
    /// Process one statement during iterative `global` collection, pushing compound children in
    /// reverse order onto `stack` while skipping nested `def`/`class` scope bodies.
    pub(super) fn step_collect_global_stmt(
        &mut self,
        stmt: &'ast Stmt,
        stack: &mut Vec<&'ast Stmt>,
    ) {
        match stmt {
            Stmt::Global(glob) => {
                for name in &glob.names {
                    self.scope_globals.push(GlobalDecl {
                        name: name.as_str(),
                        range: name.range(),
                    });
                }
            }
            Stmt::For(stmt_for) => {
                stack.extend(stmt_for.orelse.iter().rev());
                stack.extend(stmt_for.body.iter().rev());
            }
            Stmt::While(stmt_while) => {
                stack.extend(stmt_while.orelse.iter().rev());
                stack.extend(stmt_while.body.iter().rev());
            }
            Stmt::If(stmt_if) => {
                for clause in stmt_if.elif_else_clauses.iter().rev() {
                    stack.extend(clause.body.iter().rev());
                }
                stack.extend(stmt_if.body.iter().rev());
            }
            Stmt::With(stmt_with) => stack.extend(stmt_with.body.iter().rev()),
            Stmt::Match(stmt_match) => {
                for case in stmt_match.cases.iter().rev() {
                    stack.extend(case.body.iter().rev());
                }
            }
            Stmt::Try(stmt_try) => {
                stack.extend(stmt_try.finalbody.iter().rev());
                stack.extend(stmt_try.orelse.iter().rev());
                for handler in stmt_try.handlers.iter().rev() {
                    let ExceptHandler::ExceptHandler(except_handler) = handler;
                    stack.extend(except_handler.body.iter().rev());
                }
                stack.extend(stmt_try.body.iter().rev());
            }
            Stmt::FunctionDef(_)
            | Stmt::ClassDef(_)
            | Stmt::Import(_)
            | Stmt::ImportFrom(_)
            | Stmt::Assign(_)
            | Stmt::AnnAssign(_)
            | Stmt::AugAssign(_)
            | Stmt::TypeAlias(_)
            | Stmt::Delete(_)
            | Stmt::Nonlocal(_)
            | Stmt::Return(_)
            | Stmt::Raise(_)
            | Stmt::Assert(_)
            | Stmt::Expr(_)
            | Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => {}
        }
    }
}

/// Outcome of resolving a `Load` `ExprName` against [`SemanticArena`].
#[derive(Clone, Copy)]
pub(in super::super) enum ArenaReadResult {
    /// Resolved via a binding present directly in the active scope.
    ResolvedLocal(BindingId),
    /// Resolved via an enclosing/global binding (not directly in the active scope).
    ResolvedOuter(BindingId),
    /// Resolved to a Python builtin or implicit class global (`__module__`, `__qualname__`).
    Builtin,
    /// Unbound / not found / unbound local / wildcard import.
    Unbound,
}

/// Outcome of looking up a symbol in [`SemanticArena`] without recording a read reference.
#[derive(Clone, Copy)]
pub(in super::super) enum ArenaSymbol {
    /// Concrete lexical binding.
    Binding(BindingId),
    /// Python builtin.
    Builtin,
    /// Unbound name.
    Unbound,
}

/// Outcome of resolving `nonlocal name` in enclosing function scopes.
#[derive(Clone, Copy)]
pub(in super::super) enum NonlocalLookup {
    /// No matching enclosing non-module, non-class binding exists.
    Absent,
    /// Enclosing target `BindingId`.
    Found(BindingId),
}

/// Control-flow step returned by [`SemanticArena::resolve_load_hit`].
enum LoadStep {
    /// Continue climbing enclosing scopes (e.g. non-stub module-level bare annotation).
    Continue,
    /// Load resolved to concrete lexical binding `BindingId`.
    Resolved(BindingId),
    /// Load resolved as unbound.
    Unbound,
}

impl SemanticArena<'_, '_> {
    /// Resolve a `nonlocal name` declaration to the closest enclosing function/type/generator binding.
    pub(in super::super) fn nonlocal(
        &self,
        name: &str,
    ) -> Result<NonlocalLookup, ArenaHandleError> {
        for sid in self.ancestor_ids(self.scope_id).skip(1) {
            let kind = self.scope_kind(sid)?;
            if matches!(
                kind,
                ArenaScopeKind::Module | ArenaScopeKind::Class | ArenaScopeKind::DunderClassCell
            ) {
                continue;
            }
            if let OptBinding::Some(bid) = self.scope_get(sid, name)? {
                return Ok(NonlocalLookup::Found(bid));
            }
        }
        Ok(NonlocalLookup::Absent)
    }

    /// Mark an aliased submodule import as used when its top-level module alias is loaded.
    fn resolve_submodule_alias(
        &self,
        symbol: &str,
        scope_id: ScopeId,
        bid: BindingId,
    ) -> Result<OptBinding, ArenaHandleError> {
        if self.binding(bid)?.kind != ArenaBindingKind::Import {
            return Ok(OptBinding::None);
        }
        let Some(meta) = self.import_meta.get(&bid) else {
            return Ok(OptBinding::None);
        };
        let OptIdent::Some(segment) = meta.last_segment else {
            return Ok(OptBinding::None);
        };
        if segment == symbol {
            return Ok(OptBinding::None);
        }
        let OptBinding::Some(sub_bid) = self.scope_get(scope_id, segment)? else {
            return Ok(OptBinding::None);
        };
        if self.binding(sub_bid)?.kind != ArenaBindingKind::SubmoduleImport {
            return Ok(OptBinding::None);
        }
        let Some(sub_meta) = self.import_meta.get(&sub_bid) else {
            return Ok(OptBinding::None);
        };
        if meta.module != sub_meta.module {
            return Ok(OptBinding::None);
        }
        Ok(OptBinding::Some(sub_bid))
    }

    /// Look up `symbol` in the active scope without recording any read references.
    pub(in super::super) fn lookup_symbol(
        &self,
        symbol: &str,
    ) -> Result<ArenaSymbol, ArenaHandleError> {
        if self.in_forward_reference() == Flag::Raised {
            match self.scope_get(ScopeId::global(), symbol)? {
                OptBinding::Some(bid) if self.binding(bid)?.is_unbound() == Flag::Lowered => {
                    return Ok(ArenaSymbol::Binding(bid));
                }
                OptBinding::None if self.is_builtin_name(IdentSlice(symbol)) == Flag::Raised => {
                    return Ok(ArenaSymbol::Builtin);
                }
                OptBinding::Some(_) | OptBinding::None => {}
            }
        }
        let mut class_vars_visible = Flag::Raised;
        for (index, sid) in self.ancestor_ids(self.scope_id).enumerate() {
            let scope = self
                .scopes
                .get(sid.index())
                .ok_or(ArenaHandleError::InvalidScope(sid))?;
            if scope.kind == ArenaScopeKind::Class && class_vars_visible == Flag::Lowered {
                continue;
            }
            class_vars_visible = if class_vars_visible == Flag::Raised
                && matches!(
                    (scope.kind, index),
                    (ArenaScopeKind::Type, 0) | (ArenaScopeKind::DunderClassCell, 1)
                ) {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            if let OptBinding::Some(bid) = self.scope_get(sid, symbol)? {
                match self.binding(bid)?.kind {
                    ArenaBindingKind::Annotation => continue,
                    ArenaBindingKind::Deletion
                    | ArenaBindingKind::UnboundException(OptBinding::None) => {
                        return Ok(ArenaSymbol::Unbound);
                    }
                    ArenaBindingKind::UnboundException(OptBinding::Some(restored)) => {
                        return Ok(ArenaSymbol::Binding(restored));
                    }
                    ArenaBindingKind::Argument
                    | ArenaBindingKind::NamedExprAssignment
                    | ArenaBindingKind::Assignment
                    | ArenaBindingKind::TypeParam
                    | ArenaBindingKind::LoopVar
                    | ArenaBindingKind::WithItemVar
                    | ArenaBindingKind::ClassDefinition
                    | ArenaBindingKind::FunctionDefinition
                    | ArenaBindingKind::FutureImport
                    | ArenaBindingKind::Import
                    | ArenaBindingKind::FromImport
                    | ArenaBindingKind::SubmoduleImport
                    | ArenaBindingKind::BoundException
                    | ArenaBindingKind::Global(_)
                    | ArenaBindingKind::Nonlocal(_)
                    | ArenaBindingKind::DunderClassCell => return Ok(ArenaSymbol::Binding(bid)),
                }
            }
            if index == 0
                && scope.kind == ArenaScopeKind::Class
                && matches!(symbol, "__module__" | "__qualname__")
            {
                return Ok(ArenaSymbol::Unbound);
            }
        }
        if self.is_builtin_name(IdentSlice(symbol)) == Flag::Raised {
            Ok(ArenaSymbol::Builtin)
        } else {
            Ok(ArenaSymbol::Unbound)
        }
    }

    /// Resolve a binding hit `bid` inside `sid` during `resolve_load`.
    fn resolve_load_hit(
        &mut self,
        name: &ExprName,
        sid: ScopeId,
        bid: BindingId,
    ) -> Result<LoadStep, ArenaHandleError> {
        let sym = name.id.as_str();
        self.add_ref_load(bid)?;
        if let OptBinding::Some(sub) = self.resolve_submodule_alias(sym, sid, bid)? {
            self.add_ref_load(sub)?;
        }
        let binding = *self.binding(bid)?;
        let kind = binding.kind;
        let bind_scope = binding.scope;
        match kind {
            ArenaBindingKind::Annotation if self.in_stub_file() == Flag::Lowered => {
                if self.scope_kind(bind_scope)? == ArenaScopeKind::Function {
                    Ok(LoadStep::Unbound)
                } else {
                    Ok(LoadStep::Continue)
                }
            }
            ArenaBindingKind::Deletion => {
                if self.in_stub_file() == Flag::Raised
                    && let OptBinding::Some(shadowed) = binding.shadowed_in_scope
                    && self.binding(shadowed)?.is_unbound() == Flag::Lowered
                    && name.range.start() < binding.range.start()
                {
                    self.add_ref_load(shadowed)?;
                    return Ok(LoadStep::Resolved(shadowed));
                }
                Ok(LoadStep::Unbound)
            }
            ArenaBindingKind::UnboundException(OptBinding::None) => Ok(LoadStep::Unbound),
            ArenaBindingKind::UnboundException(OptBinding::Some(restored)) => {
                self.add_ref_load(restored)?;
                if let OptBinding::Some(sub) = self.resolve_submodule_alias(sym, sid, restored)? {
                    self.add_ref_load(sub)?;
                }
                Ok(LoadStep::Resolved(restored))
            }
            ArenaBindingKind::Global(OptBinding::Some(target))
            | ArenaBindingKind::Nonlocal(target) => {
                self.add_ref_load(target)?;
                Ok(LoadStep::Resolved(target))
            }
            ArenaBindingKind::Annotation
            | ArenaBindingKind::Argument
            | ArenaBindingKind::NamedExprAssignment
            | ArenaBindingKind::Assignment
            | ArenaBindingKind::TypeParam
            | ArenaBindingKind::LoopVar
            | ArenaBindingKind::WithItemVar
            | ArenaBindingKind::ClassDefinition
            | ArenaBindingKind::FunctionDefinition
            | ArenaBindingKind::FutureImport
            | ArenaBindingKind::Import
            | ArenaBindingKind::FromImport
            | ArenaBindingKind::SubmoduleImport
            | ArenaBindingKind::BoundException
            | ArenaBindingKind::Global(OptBinding::None)
            | ArenaBindingKind::DunderClassCell => Ok(LoadStep::Resolved(bid)),
        }
    }

    /// Resolve a `Load` `ExprName` matching `ruff_python_semantic::SemanticModel::resolve_load` 1:1.
    pub(in super::super) fn resolve_load(
        &mut self,
        name: &ExprName,
    ) -> Result<ArenaReadResult, ArenaHandleError> {
        let sym = name.id.as_str();
        if self.in_forward_reference() == Flag::Raised {
            match self.scope_get(ScopeId::global(), sym)? {
                OptBinding::Some(bid) if self.binding(bid)?.is_unbound() == Flag::Lowered => {
                    self.add_ref_load(bid)?;
                    if let OptBinding::Some(sub) =
                        self.resolve_submodule_alias(sym, ScopeId::global(), bid)?
                    {
                        self.add_ref_load(sub)?;
                    }
                    return Ok(if self.scope_id.is_global() {
                        ArenaReadResult::ResolvedLocal(bid)
                    } else {
                        ArenaReadResult::ResolvedOuter(bid)
                    });
                }
                OptBinding::None if self.is_builtin_name(IdentSlice(sym)) == Flag::Raised => {
                    return Ok(ArenaReadResult::Builtin);
                }
                OptBinding::Some(_) | OptBinding::None => {}
            }
        }
        let mut class_vars_visible = Flag::Raised;
        let mut cur_scope = OptScopeId::Some(self.scope_id);
        let mut index = 0_usize;
        while let OptScopeId::Some(sid) = cur_scope {
            let scope = *self
                .scopes
                .get(sid.index())
                .ok_or(ArenaHandleError::InvalidScope(sid))?;
            cur_scope = scope.parent;
            let step = index;
            index += 1;
            if scope.kind == ArenaScopeKind::Class && class_vars_visible == Flag::Lowered {
                continue;
            }
            class_vars_visible = if class_vars_visible == Flag::Raised
                && matches!(
                    (scope.kind, step),
                    (ArenaScopeKind::Type, 0) | (ArenaScopeKind::DunderClassCell, 1)
                ) {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            if let OptBinding::Some(bid) = self.scope_get(sid, sym)? {
                match self.resolve_load_hit(name, sid, bid)? {
                    LoadStep::Continue => {}
                    LoadStep::Resolved(resolved) => {
                        return Ok(if step == 0 {
                            ArenaReadResult::ResolvedLocal(resolved)
                        } else {
                            ArenaReadResult::ResolvedOuter(resolved)
                        });
                    }
                    LoadStep::Unbound => return Ok(ArenaReadResult::Unbound),
                }
            }
            if step == 0
                && scope.kind == ArenaScopeKind::Class
                && matches!(sym, "__module__" | "__qualname__")
            {
                return Ok(ArenaReadResult::Builtin);
            }
        }
        if self.is_builtin_name(IdentSlice(sym)) == Flag::Raised {
            Ok(ArenaReadResult::Builtin)
        } else {
            Ok(ArenaReadResult::Unbound)
        }
    }
}
