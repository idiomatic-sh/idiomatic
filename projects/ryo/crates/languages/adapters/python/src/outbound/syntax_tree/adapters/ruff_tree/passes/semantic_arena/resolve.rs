//! Python LEGB name-load, symbol-lookup, `nonlocal`, and submodule-alias resolution over [`SemanticArena`].

use super::super::super::types::IdentSlice;
use super::super::semantic_types::{ArenaBindingKind, ArenaScopeKind, OptBinding, OptScopeId};
use super::{OptIdent, SemanticArena};
use ruff_python_ast::ExprName;
use ruff_python_semantic::{BindingId, ScopeId};
use ryo_language::Flag;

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
    pub(in super::super) fn nonlocal(&self, name: &str) -> NonlocalLookup {
        for sid in self.ancestor_ids(self.scope_id).skip(1) {
            let Some(scope) = self.scopes.get(sid.index()) else {
                continue;
            };
            if matches!(scope.kind, ArenaScopeKind::Module | ArenaScopeKind::Class) {
                continue;
            }
            if let OptBinding::Some(bid) = self.scope_get(sid, name) {
                return NonlocalLookup::Found(bid);
            }
        }
        NonlocalLookup::Absent
    }

    /// Mark an aliased submodule import as used when its top-level module alias is loaded.
    fn resolve_submodule_alias(
        &self,
        symbol: &str,
        scope_id: ScopeId,
        bid: BindingId,
    ) -> OptBinding {
        if self.binding(bid).kind != ArenaBindingKind::Import {
            return OptBinding::None;
        }
        let Some(meta) = self.import_meta.get(&bid) else {
            return OptBinding::None;
        };
        let OptIdent::Some(segment) = meta.last_segment else {
            return OptBinding::None;
        };
        if segment == symbol {
            return OptBinding::None;
        }
        let OptBinding::Some(sub_bid) = self.scope_get(scope_id, segment) else {
            return OptBinding::None;
        };
        if self.binding(sub_bid).kind != ArenaBindingKind::SubmoduleImport {
            return OptBinding::None;
        }
        let Some(sub_meta) = self.import_meta.get(&sub_bid) else {
            return OptBinding::None;
        };
        if meta.module != sub_meta.module {
            return OptBinding::None;
        }
        OptBinding::Some(sub_bid)
    }

    /// Look up `symbol` in the active scope without recording any read references.
    pub(in super::super) fn lookup_symbol(&self, symbol: &str) -> ArenaSymbol {
        if self.in_forward_reference() == Flag::Raised {
            match self.scope_get(ScopeId::global(), symbol) {
                OptBinding::Some(bid) if self.binding(bid).is_unbound() == Flag::Lowered => {
                    return ArenaSymbol::Binding(bid);
                }
                OptBinding::None if self.is_builtin_name(IdentSlice(symbol)) == Flag::Raised => {
                    return ArenaSymbol::Builtin;
                }
                OptBinding::Some(_) | OptBinding::None => {}
            }
        }
        let mut class_vars_visible = Flag::Raised;
        for (index, sid) in self.ancestor_ids(self.scope_id).enumerate() {
            let Some(scope) = self.scopes.get(sid.index()) else {
                continue;
            };
            if scope.kind == ArenaScopeKind::Class && class_vars_visible == Flag::Lowered {
                continue;
            }
            class_vars_visible = if matches!(
                (scope.kind, index),
                (ArenaScopeKind::Type, 0) | (ArenaScopeKind::DunderClassCell, 1)
            ) {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            if let OptBinding::Some(bid) = self.scope_get(sid, symbol) {
                match self.binding(bid).kind {
                    ArenaBindingKind::Annotation => continue,
                    ArenaBindingKind::Deletion
                    | ArenaBindingKind::UnboundException(OptBinding::None) => {
                        return ArenaSymbol::Unbound;
                    }
                    ArenaBindingKind::UnboundException(OptBinding::Some(restored)) => {
                        return ArenaSymbol::Binding(restored);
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
                    | ArenaBindingKind::DunderClassCell => return ArenaSymbol::Binding(bid),
                }
            }
            if index == 0
                && scope.kind == ArenaScopeKind::Class
                && matches!(symbol, "__module__" | "__qualname__")
            {
                return ArenaSymbol::Unbound;
            }
        }
        if self.is_builtin_name(IdentSlice(symbol)) == Flag::Raised {
            ArenaSymbol::Builtin
        } else {
            ArenaSymbol::Unbound
        }
    }

    /// Resolve a binding hit `bid` inside `sid` during `resolve_load`.
    fn resolve_load_hit(&mut self, name: &ExprName, sid: ScopeId, bid: BindingId) -> LoadStep {
        let sym = name.id.as_str();
        self.add_ref_load(bid);
        if let OptBinding::Some(sub) = self.resolve_submodule_alias(sym, sid, bid) {
            self.add_ref_load(sub);
        }
        let kind = self.binding(bid).kind;
        let bind_scope = self.binding(bid).scope;
        match kind {
            ArenaBindingKind::Annotation if self.in_stub_file() == Flag::Lowered => {
                if self
                    .scopes
                    .get(bind_scope.index())
                    .is_some_and(|sc| sc.kind == ArenaScopeKind::Function)
                {
                    LoadStep::Unbound
                } else {
                    LoadStep::Continue
                }
            }
            ArenaBindingKind::Deletion => {
                if self.in_stub_file() == Flag::Raised
                    && let OptBinding::Some(shadowed) = self.binding(bid).shadowed_in_scope
                    && self.binding(shadowed).is_unbound() == Flag::Lowered
                    && name.range.start() < self.binding(bid).range.start()
                {
                    self.add_ref_load(shadowed);
                    return LoadStep::Resolved(shadowed);
                }
                LoadStep::Unbound
            }
            ArenaBindingKind::UnboundException(OptBinding::None) => LoadStep::Unbound,
            ArenaBindingKind::UnboundException(OptBinding::Some(restored)) => {
                self.add_ref_load(restored);
                if let OptBinding::Some(sub) = self.resolve_submodule_alias(sym, sid, restored) {
                    self.add_ref_load(sub);
                }
                LoadStep::Resolved(restored)
            }
            ArenaBindingKind::Global(OptBinding::Some(target))
            | ArenaBindingKind::Nonlocal(target) => {
                self.add_ref_load(target);
                LoadStep::Resolved(target)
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
            | ArenaBindingKind::DunderClassCell => LoadStep::Resolved(bid),
        }
    }

    /// Resolve a `Load` `ExprName` matching `ruff_python_semantic::SemanticModel::resolve_load` 1:1.
    pub(in super::super) fn resolve_load(&mut self, name: &ExprName) -> ArenaReadResult {
        let sym = name.id.as_str();
        if self.in_forward_reference() == Flag::Raised {
            match self.scope_get(ScopeId::global(), sym) {
                OptBinding::Some(bid) if self.binding(bid).is_unbound() == Flag::Lowered => {
                    self.add_ref_load(bid);
                    if let OptBinding::Some(sub) =
                        self.resolve_submodule_alias(sym, ScopeId::global(), bid)
                    {
                        self.add_ref_load(sub);
                    }
                    return if self.scope_id.is_global() {
                        ArenaReadResult::ResolvedLocal(bid)
                    } else {
                        ArenaReadResult::ResolvedOuter(bid)
                    };
                }
                OptBinding::None if self.is_builtin_name(IdentSlice(sym)) == Flag::Raised => {
                    return ArenaReadResult::Builtin;
                }
                OptBinding::Some(_) | OptBinding::None => {}
            }
        }
        let mut class_vars_visible = Flag::Raised;
        let mut cur_scope = OptScopeId::Some(self.scope_id);
        let mut index = 0_usize;
        while let OptScopeId::Some(sid) = cur_scope {
            let Some(scope) = self.scopes.get(sid.index()).copied() else {
                break;
            };
            cur_scope = scope.parent;
            let step = index;
            index += 1;
            if scope.kind == ArenaScopeKind::Class && class_vars_visible == Flag::Lowered {
                continue;
            }
            class_vars_visible = if matches!(
                (scope.kind, step),
                (ArenaScopeKind::Type, 0) | (ArenaScopeKind::DunderClassCell, 1)
            ) {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            if let OptBinding::Some(bid) = self.scope_get(sid, sym) {
                match self.resolve_load_hit(name, sid, bid) {
                    LoadStep::Continue => {}
                    LoadStep::Resolved(resolved) => {
                        return if step == 0 {
                            ArenaReadResult::ResolvedLocal(resolved)
                        } else {
                            ArenaReadResult::ResolvedOuter(resolved)
                        };
                    }
                    LoadStep::Unbound => return ArenaReadResult::Unbound,
                }
            }
            if step == 0
                && scope.kind == ArenaScopeKind::Class
                && matches!(sym, "__module__" | "__qualname__")
            {
                return ArenaReadResult::Builtin;
            }
        }
        if self.is_builtin_name(IdentSlice(sym)) == Flag::Raised {
            ArenaReadResult::Builtin
        } else {
            ArenaReadResult::Unbound
        }
    }
}
