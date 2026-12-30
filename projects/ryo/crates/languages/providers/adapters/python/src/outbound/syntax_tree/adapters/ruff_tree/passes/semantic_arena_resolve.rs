//! Python LEGB name-load, global-collection, symbol-lookup, `nonlocal`, and scope-depth helpers over [`SemanticArena`].

use super::super::constants::{DUNDER_MODULE, DUNDER_QUALNAME};
use super::super::types::{AccessCount, IdentSlice, ScopeDepth};
use super::semantic_arena::{GlobalDecl, OptIdent, SemanticArena};
use super::semantic_types::{
    ArenaBinding, ArenaBindingKind, ArenaHandleError, ArenaScopeKind, GlobalDeclCount,
    GlobalDeclIdx, OptBinding, OptScopeId, QualPrefix, SemanticAnchor,
};
use ruff_python_ast::{ExceptHandler, ExprName, Stmt};
use ruff_python_semantic::{BindingFlags, BindingId, ScopeId};
use ruff_text_size::Ranged as _;
use ryo_language::Flag;

/// Cohesive iterative collector scanning a statement slice for direct `global` declarations.
struct GlobalCollector<'ast, 'out> {
    /// Destination flat global-declaration log owned by `SemanticArena`.
    out: &'out mut Vec<GlobalDecl<'ast>>,
    /// Explicit LIFO statement worklist avoiding native-stack recursion.
    stack: Vec<&'ast Stmt>,
}

impl GlobalCollector<'_, '_> {
    /// Process all statements in `self.stack`, skipping nested `def`/`class` scope bodies.
    fn drain(&mut self) {
        while let Some(stmt) = self.stack.pop() {
            match stmt {
                Stmt::Global(glob) => {
                    self.out.extend(glob.names.iter().map(|name| GlobalDecl {
                        name: IdentSlice(name.as_str()),
                        range: name.range(),
                    }));
                }
                Stmt::For(stmt_for) => {
                    self.stack.extend(stmt_for.orelse.iter().rev());
                    self.stack.extend(stmt_for.body.iter().rev());
                }
                Stmt::While(stmt_while) => {
                    self.stack.extend(stmt_while.orelse.iter().rev());
                    self.stack.extend(stmt_while.body.iter().rev());
                }
                Stmt::If(stmt_if) => {
                    self.stack.extend(
                        stmt_if
                            .elif_else_clauses
                            .iter()
                            .rev()
                            .flat_map(|clause| clause.body.iter().rev()),
                    );
                    self.stack.extend(stmt_if.body.iter().rev());
                }
                Stmt::With(stmt_with) => self.stack.extend(stmt_with.body.iter().rev()),
                Stmt::Match(stmt_match) => {
                    self.stack.extend(
                        stmt_match
                            .cases
                            .iter()
                            .rev()
                            .flat_map(|case| case.body.iter().rev()),
                    );
                }
                Stmt::Try(stmt_try) => {
                    self.stack.extend(stmt_try.finalbody.iter().rev());
                    self.stack.extend(stmt_try.orelse.iter().rev());
                    self.stack
                        .extend(stmt_try.handlers.iter().rev().flat_map(|handler| {
                            let ExceptHandler::ExceptHandler(except_handler) = handler;
                            except_handler.body.iter().rev()
                        }));
                    self.stack.extend(stmt_try.body.iter().rev());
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
}

/// Outcome of resolving a `Load` `ExprName` against [`SemanticArena`].
#[derive(Clone, Copy)]
pub(super) enum ArenaReadResult {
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
pub(super) enum ArenaSymbol {
    /// Concrete lexical binding.
    Binding(BindingId),
    /// Python builtin.
    Builtin,
    /// Unbound name.
    Unbound,
}

/// Outcome of resolving `nonlocal name` in enclosing function scopes.
#[derive(Clone, Copy)]
pub(super) enum NonlocalLookup {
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

impl<'ast> SemanticArena<'ast, '_> {
    /// Collect all `global` declarations directly inside `body` iteratively (zero native recursion),
    /// synthesizing module-scope bindings in non-top-level scopes matching `SemanticModel::set_globals`.
    pub(super) fn collect_globals_from_body(
        &mut self,
        body: &'ast [Stmt],
    ) -> Result<(), ArenaHandleError> {
        let start = self.scope_globals.len();
        let mut stack = Vec::with_capacity(body.len());
        stack.extend(body.iter().rev());
        GlobalCollector {
            out: &mut self.scope_globals,
            stack,
        }
        .drain();
        let end = self.scope_globals.len();
        let len = end.saturating_sub(start);
        if len == 0 {
            return Ok(());
        }
        let Ok(raw_start) = u32::try_from(start) else {
            return Err(ArenaHandleError::CapacityOverflow);
        };
        let Ok(raw_len) = u32::try_from(len) else {
            return Err(ArenaHandleError::CapacityOverflow);
        };
        let scope = self
            .scopes
            .get_mut(self.scope_id.index())
            .ok_or(ArenaHandleError::InvalidScope(self.scope_id))?;
        scope.globals_start = GlobalDeclIdx(raw_start);
        scope.globals_len = GlobalDeclCount(raw_len);
        if !self.scope_id.is_global() {
            for idx in (start..end).rev() {
                let Some(&decl) = self.scope_globals.get(idx) else {
                    continue;
                };
                let should_synthesize = match self.scope_get(ScopeId::global(), decl.name)? {
                    OptBinding::Some(existing) => self.binding(existing)?.is_unbound(),
                    OptBinding::None => {
                        if self.is_builtin_name(decl.name) == Flag::Raised {
                            Flag::Lowered
                        } else {
                            Flag::Raised
                        }
                    }
                };
                if should_synthesize == Flag::Raised {
                    let Ok(raw) = u32::try_from(self.bindings.len()) else {
                        return Err(ArenaHandleError::CapacityOverflow);
                    };
                    let id = BindingId::from_u32(raw);
                    self.bindings.push(ArenaBinding {
                        range: decl.range,
                        scope: ScopeId::global(),
                        kind: ArenaBindingKind::Assignment,
                        flags: BindingFlags::empty(),
                        branch: self.branch_id,
                        shadowed_in_scope: OptBinding::None,
                        all_reads: AccessCount(0),
                        value_reads: AccessCount(0),
                        extra_writes: AccessCount(0),
                        qual_prefix: QualPrefix::NONE,
                        decl_node: SemanticAnchor::Absent,
                    });
                    let prev = self.scope_add(ScopeId::global(), decl.name, id)?;
                    debug_assert!(
                        matches!(prev, OptBinding::None | OptBinding::Some(_)),
                        "synthesized global binding added"
                    );
                }
            }
        }
        Ok(())
    }

    /// Resolve a `nonlocal name` declaration to the closest enclosing function/type/generator binding.
    pub(super) fn nonlocal(
        &self,
        name: IdentSlice<'_>,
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
        symbol: IdentSlice<'_>,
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
    pub(super) fn lookup_symbol(
        &self,
        symbol: IdentSlice<'_>,
    ) -> Result<ArenaSymbol, ArenaHandleError> {
        if self.in_forward_reference() == Flag::Raised {
            match self.scope_get(ScopeId::global(), symbol)? {
                OptBinding::Some(bid) if self.binding(bid)?.is_unbound() == Flag::Lowered => {
                    return Ok(ArenaSymbol::Binding(bid));
                }
                OptBinding::None if self.is_builtin_name(symbol) == Flag::Raised => {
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
                && matches!(symbol.0, DUNDER_MODULE | DUNDER_QUALNAME)
            {
                return Ok(ArenaSymbol::Unbound);
            }
        }
        if self.is_builtin_name(symbol) == Flag::Raised {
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
        let sym = IdentSlice(name.id.as_str());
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
    pub(super) fn resolve_load(
        &mut self,
        name: &ExprName,
    ) -> Result<ArenaReadResult, ArenaHandleError> {
        let sym = IdentSlice(name.id.as_str());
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
                OptBinding::None if self.is_builtin_name(sym) == Flag::Raised => {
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
                && matches!(sym.0, DUNDER_MODULE | DUNDER_QUALNAME)
            {
                return Ok(ArenaReadResult::Builtin);
            }
        }
        if self.is_builtin_name(sym) == Flag::Raised {
            Ok(ArenaReadResult::Builtin)
        } else {
            Ok(ArenaReadResult::Unbound)
        }
    }
}

/// Populate `out_depths` with lexical nesting depth for every scope in `arena.scopes`.
pub(super) fn compute_scope_depths(
    arena: &SemanticArena<'_, '_>,
    out_depths: &mut Vec<ScopeDepth>,
) -> Result<(), ArenaHandleError> {
    out_depths.clear();
    out_depths.resize(arena.scopes.len(), ScopeDepth(0));
    for (idx, scope) in arena.scopes.iter().enumerate().skip(1) {
        let parent_depth = match scope.parent {
            OptScopeId::Some(parent) => {
                out_depths
                    .get(parent.index())
                    .ok_or(ArenaHandleError::InvalidScope(parent))?
                    .0
            }
            OptScopeId::None => 0,
        };
        if let Some(slot) = out_depths.get_mut(idx) {
            *slot = ScopeDepth(parent_depth.saturating_add(1));
        }
    }
    Ok(())
}

/// Return the first non-proxy lexical binding in a scope's chain starting at `head_bid`.
fn first_lexical_binding(
    arena: &SemanticArena<'_, '_>,
    head_bid: BindingId,
) -> Result<OptBinding, ArenaHandleError> {
    for bid in arena.shadowed_bindings(head_bid) {
        if !matches!(
            arena.binding(bid)?.kind,
            ArenaBindingKind::Deletion
                | ArenaBindingKind::UnboundException(_)
                | ArenaBindingKind::Global(_)
                | ArenaBindingKind::Nonlocal(_)
        ) {
            return Ok(OptBinding::Some(bid));
        }
    }
    Ok(OptBinding::None)
}

/// Find the nearest enclosing-scope lexical binding shadowed by `name` in `scope_id`.
pub(super) fn find_shadowed_enclosing(
    arena: &SemanticArena<'_, '_>,
    scope_id: ScopeId,
    name: IdentSlice<'_>,
) -> Result<OptBinding, ArenaHandleError> {
    for anc_id in arena.ancestor_ids(scope_id).skip(1) {
        if arena.scope_kind(anc_id)? == ArenaScopeKind::Class {
            continue;
        }
        if let OptBinding::Some(head_bid) = arena.scope_get(anc_id, name)?
            && let OptBinding::Some(found) = first_lexical_binding(arena, head_bid)?
        {
            return Ok(OptBinding::Some(found));
        }
    }
    Ok(OptBinding::None)
}
