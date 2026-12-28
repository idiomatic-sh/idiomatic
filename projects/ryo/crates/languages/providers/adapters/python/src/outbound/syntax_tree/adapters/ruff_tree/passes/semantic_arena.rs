//! Compact flat arena storing Python scopes, bindings, and intrusive shadow chains without per-scope `HashMap`s.

mod resolve;

use super::super::types::IdentSlice;
use super::semantic_types::{
    ArenaBinding, ArenaBindingKind, ArenaHandleError, ArenaScope, ArenaScopeKind, ArenaSnapshot,
    ImportPrefixEntry, ModulePrefixId, OptBinding, OptBranchId, OptHeadIdx, OptModulePrefix,
    OptScopeId, QualPrefix, SemanticAnchor,
};
use compact_str::CompactString;
use ruff_python_ast::{PySourceType, PythonVersion, Stmt};
use ruff_python_semantic::{BindingFlags, BindingId, ScopeId, SemanticModelFlags};
use ruff_python_stdlib::builtins;
use ruff_text_size::TextRange;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::Flag;

pub(super) use self::resolve::{ArenaReadResult, ArenaSymbol, NonlocalLookup};

/// Typed index into [`SemanticArena::scope_heads`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HeadIdx(pub(super) u32);

/// Borrowed optional identifier slice (zero bare `Option` in production structs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OptIdent<'ast> {
    /// No identifier recorded.
    None,
    /// Borrowed AST identifier slice.
    Some(&'ast str),
}

/// Borrowed submodule-alias metadata stored only for `Import` / `SubmoduleImport` bindings.
#[derive(Clone, Copy)]
pub(super) struct ImportMeta<'ast> {
    /// Top-level module name (`pyarrow` in `import pyarrow as pa` or `import pyarrow.csv`).
    pub(super) module: &'ast str,
    /// Final module segment for `Import` alias lookup (`OptIdent::None` for `SubmoduleImport`).
    pub(super) last_segment: OptIdent<'ast>,
}

/// One unique bound-name chain head inside a lexical scope.
#[derive(Clone, Copy)]
pub(super) struct ScopeHead<'ast> {
    /// Bound identifier text borrowed directly from the AST.
    pub(super) name: &'ast str,
    /// Most recent `BindingId` bound to `name` in this scope.
    pub(super) head: BindingId,
    /// Intrusive linked-list pointer to the previous unique name head in the same scope.
    pub(super) next: OptHeadIdx,
}

/// Reusable worker-local buffers lent into [`SemanticArena::new`].
pub(super) struct ArenaBuffers<'s> {
    /// Reusable lexical scope table.
    pub(super) scopes: &'s mut Vec<ArenaScope>,
    /// Reusable flat binding arena.
    pub(super) bindings: &'s mut Vec<ArenaBinding>,
    /// Deduplicated module-prefix strings shared directly with `PySemantic::module_prefixes`.
    pub(super) module_prefixes: &'s mut Vec<Box<str>>,
    /// Compact `O(K + L)` import prefix entries shared directly with `PySemantic::import_prefixes`.
    pub(super) import_prefixes: &'s mut Vec<ImportPrefixEntry>,
}

/// One `global name` declaration collected from a scope's statement body.
#[derive(Clone, Copy)]
pub(super) struct GlobalDecl<'ast> {
    /// Declared global identifier slice borrowed from the AST.
    pub(super) name: &'ast str,
    /// Source byte range of the `global` identifier.
    pub(super) range: TextRange,
}

/// Flat arena storing Python scopes, bindings, intrusive shadow chains, and globals for one file.
pub(super) struct SemanticArena<'ast, 's> {
    /// Target Python version for stdlib builtin tables.
    pub(super) target_version: PythonVersion,
    /// Ruff Python dialect (`Python` or `Stub`).
    pub(super) source_type: PySourceType,
    /// Reusable lexical scope table (index `0` is always the module root scope).
    pub(super) scopes: &'s mut Vec<ArenaScope>,
    /// Active lexical scope ordinal.
    pub(super) scope_id: ScopeId,
    /// Active semantic flags (`STUB_FILE`, `FUTURE_ANNOTATIONS`, `TYPING_ONLY_ANNOTATION`, etc.).
    pub(super) flags: SemanticModelFlags,
    /// Active branch identifier for O(1) sibling-branch alias checks.
    pub(super) branch_id: OptBranchId,
    /// Monotonic allocator for unique branch IDs.
    next_branch_id: u32,
    /// Reusable flat binding arena indexed by `BindingId::index()`.
    pub(super) bindings: &'s mut Vec<ArenaBinding>,
    /// Sparse map of `BindingId -> ImportMeta` populated only for `Import` / `SubmoduleImport` (~5/file).
    import_meta: FxHashMap<BindingId, ImportMeta<'ast>>,
    /// Flat unique-name chain heads across all scopes.
    pub(super) scope_heads: Vec<ScopeHead<'ast>>,
    /// Single flat lookup table mapping `(ScopeId, name)` -> `HeadIdx` (zero per-scope `HashMap`s).
    name_table: FxHashMap<(ScopeId, &'ast str), HeadIdx>,
    /// Flat array of `global` statement declarations referenced by `ArenaScope::globals_start..len`.
    scope_globals: Vec<GlobalDecl<'ast>>,
    /// Deduplicated module-prefix strings shared directly with `PySemantic::module_prefixes`.
    pub(super) module_prefixes: &'s mut Vec<Box<str>>,
    /// Compact `O(K + L)` import prefix entries shared directly with `PySemantic::import_prefixes`.
    pub(super) import_prefixes: &'s mut Vec<ImportPrefixEntry>,
    /// Borrowed interner deduplicating module prefix strings in O(L) with zero key clones.
    module_intern: FxHashMap<&'ast str, ModulePrefixId>,
    /// Borrowed interner deduplicating `(OptModulePrefix, member)` import entries in O(K).
    import_intern: FxHashMap<(OptModulePrefix, &'ast str), u32>,
}

/// Whether `name` is a version-appropriate Python builtin or magic global.
#[inline]
pub(in super::super) fn is_builtin_name(
    name: IdentSlice<'_>,
    target_version: PythonVersion,
    source_type: PySourceType,
) -> Flag {
    let minor = target_version.minor;
    let is_magic_global = matches!(
        name.0,
        "WindowsError" | "__annotations__" | "__builtins__" | "__warningregistry__" | "__file__"
    ) || (minor < 15 && name.0 == "__cached__")
        || (minor >= 14 && name.0 == "__annotate__");
    if is_magic_global || builtins::is_python_builtin(name.0, minor, source_type.is_ipynb()) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

impl<'ast, 's> SemanticArena<'ast, 's> {
    /// Initialize a fresh `SemanticArena` backed by reusable worker-local buffers.
    pub(super) fn new(
        source_type: PySourceType,
        target_version: PythonVersion,
        bufs: ArenaBuffers<'s>,
    ) -> Self {
        let ArenaBuffers {
            scopes,
            bindings,
            module_prefixes,
            import_prefixes,
        } = bufs;
        scopes.clear();
        scopes.push(ArenaScope {
            kind: ArenaScopeKind::Module,
            parent: OptScopeId::None,
            uses_star_imports: Flag::Lowered,
            globals_start: 0,
            globals_len: 0,
            head_list: OptHeadIdx::None,
        });
        bindings.clear();
        module_prefixes.clear();
        import_prefixes.clear();
        let flags = if source_type.is_stub() {
            SemanticModelFlags::STUB_FILE
        } else {
            SemanticModelFlags::empty()
        };
        Self {
            target_version,
            source_type,
            scopes,
            scope_id: ScopeId::global(),
            flags,
            branch_id: OptBranchId::None,
            next_branch_id: 0,
            bindings,
            import_meta: FxHashMap::with_hasher(FxBuildHasher),
            scope_heads: Vec::with_capacity(64),
            name_table: FxHashMap::with_capacity_and_hasher(64, FxBuildHasher),
            scope_globals: Vec::new(),
            module_prefixes,
            import_prefixes,
            module_intern: FxHashMap::with_hasher(FxBuildHasher),
            import_intern: FxHashMap::with_hasher(FxBuildHasher),
        }
    }

    /// Intern a shared module prefix string once (`O(L)` total storage across all imported members).
    pub(super) fn intern_module_prefix(&mut self, module: &'ast str) -> ModulePrefixId {
        if let Some(&id) = self.module_intern.get(module) {
            return id;
        }
        let Ok(raw) = u32::try_from(self.module_prefixes.len()) else {
            return ModulePrefixId(u32::MAX);
        };
        let id = ModulePrefixId(raw);
        self.module_prefixes.push(Box::from(module));
        let prev = self.module_intern.insert(module, id);
        debug_assert!(prev.is_none(), "freshly interned module prefix is unique");
        id
    }

    /// Intern a whole-module import prefix (`import pkg` / `import pkg.sub as ps`) in `O(L)`.
    pub(super) fn intern_module_import(&mut self, module: &'ast str) -> QualPrefix {
        let key = (OptModulePrefix::None, module);
        if let Some(&idx) = self.import_intern.get(&key) {
            return QualPrefix::import(idx);
        }
        let module_id = self.intern_module_prefix(module);
        if module_id.0 == u32::MAX {
            return QualPrefix::NONE;
        }
        let Ok(idx) = u32::try_from(self.import_prefixes.len()) else {
            return QualPrefix::NONE;
        };
        self.import_prefixes
            .push(ImportPrefixEntry::Module(module_id));
        let prev = self.import_intern.insert(key, idx);
        debug_assert!(prev.is_none(), "freshly interned module import is unique");
        QualPrefix::import(idx)
    }

    /// Intern a `from <module> import <member>` prefix sharing `module_id` in `O(1)` extra bytes per member.
    pub(super) fn intern_from_import(
        &mut self,
        module_id: ModulePrefixId,
        member: &'ast str,
    ) -> QualPrefix {
        if module_id.0 == u32::MAX {
            return QualPrefix::NONE;
        }
        let key = (OptModulePrefix::Some(module_id), member);
        if let Some(&idx) = self.import_intern.get(&key) {
            return QualPrefix::import(idx);
        }
        let Ok(idx) = u32::try_from(self.import_prefixes.len()) else {
            return QualPrefix::NONE;
        };
        self.import_prefixes.push(ImportPrefixEntry::FromMember {
            module: module_id,
            member: CompactString::from(member),
        });
        let prev = self.import_intern.insert(key, idx);
        debug_assert!(prev.is_none(), "freshly interned from-import is unique");
        QualPrefix::import(idx)
    }

    /// Capture current scope, branch, and flag state for deferred body/expression visiting.
    #[inline]
    pub(super) const fn snapshot(&self) -> ArenaSnapshot {
        ArenaSnapshot {
            scope_id: self.scope_id,
            branch_id: self.branch_id,
            flags: self.flags,
        }
    }

    /// Restore previously captured scope, branch, and flag state.
    #[inline]
    pub(super) const fn restore(&mut self, snapshot: ArenaSnapshot) {
        self.scope_id = snapshot.scope_id;
        self.branch_id = snapshot.branch_id;
        self.flags = snapshot.flags;
    }

    /// Enter a new unique branch frame and return the previous branch for stack restoration.
    #[inline]
    pub(super) fn push_branch(&mut self) -> OptBranchId {
        let prev = self.branch_id;
        let id = self.next_branch_id;
        self.next_branch_id = self.next_branch_id.saturating_add(1);
        self.branch_id = OptBranchId::Some(id);
        prev
    }

    /// Restore the enclosing branch frame saved by [`Self::push_branch`].
    #[inline]
    pub(super) const fn restore_branch(&mut self, prev: OptBranchId) {
        self.branch_id = prev;
    }

    /// Push a new child scope under the current scope and switch into it.
    pub(super) fn push_scope(&mut self, kind: ArenaScopeKind) -> ScopeId {
        let next_raw = u32::try_from(self.scopes.len()).unwrap_or(u32::MAX);
        let id = ScopeId::from_u32(next_raw);
        self.scopes.push(ArenaScope {
            kind,
            parent: OptScopeId::Some(self.scope_id),
            uses_star_imports: Flag::Lowered,
            globals_start: 0,
            globals_len: 0,
            head_list: OptHeadIdx::None,
        });
        self.scope_id = id;
        id
    }

    /// Return to the parent of the current scope, failing loudly if `scope_id` is invalid.
    #[inline]
    pub(super) fn pop_scope(&mut self) -> Result<(), ArenaHandleError> {
        let scope = self
            .scopes
            .get(self.scope_id.index())
            .ok_or(ArenaHandleError::InvalidScope(self.scope_id))?;
        if let OptScopeId::Some(parent) = scope.parent {
            self.scope_id = parent;
        }
        Ok(())
    }

    /// Collect all `global` declarations directly inside `body` iteratively (zero native recursion),
    /// synthesizing module-scope bindings in non-top-level scopes matching `SemanticModel::set_globals`.
    pub(super) fn collect_globals_from_body(
        &mut self,
        body: &'ast [Stmt],
    ) -> Result<(), ArenaHandleError> {
        let start = self.scope_globals.len();
        let mut stack: Vec<&'ast Stmt> = Vec::with_capacity(body.len());
        stack.extend(body.iter().rev());
        while let Some(stmt) = stack.pop() {
            self.step_collect_global_stmt(stmt, &mut stack);
        }
        let end = self.scope_globals.len();
        let len = end.saturating_sub(start);
        if len == 0 {
            return Ok(());
        }
        let scope = self
            .scopes
            .get_mut(self.scope_id.index())
            .ok_or(ArenaHandleError::InvalidScope(self.scope_id))?;
        scope.globals_start = u32::try_from(start).unwrap_or(u32::MAX);
        scope.globals_len = u32::try_from(len).unwrap_or(u32::MAX);
        if !self.scope_id.is_global() {
            for idx in (start..end).rev() {
                let Some(&decl) = self.scope_globals.get(idx) else {
                    continue;
                };
                let should_synthesize = match self.scope_get(ScopeId::global(), decl.name)? {
                    OptBinding::Some(existing) => self.binding(existing)?.is_unbound(),
                    OptBinding::None => {
                        if self.is_builtin_name(IdentSlice(decl.name)) == Flag::Raised {
                            Flag::Lowered
                        } else {
                            Flag::Raised
                        }
                    }
                };
                if should_synthesize == Flag::Raised {
                    let raw = u32::try_from(self.bindings.len()).unwrap_or(u32::MAX);
                    let id = BindingId::from_u32(raw);
                    self.bindings.push(ArenaBinding {
                        range: decl.range,
                        scope: ScopeId::global(),
                        kind: ArenaBindingKind::Assignment,
                        flags: BindingFlags::empty(),
                        branch: self.branch_id,
                        shadowed_in_scope: OptBinding::None,
                        all_reads: 0,
                        value_reads: 0,
                        extra_writes: 0,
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

    /// Mark the active scope as containing a `from ... import *` wildcard import.
    #[inline]
    pub(super) fn mark_star_import(&mut self) -> Result<(), ArenaHandleError> {
        let scope = self
            .scopes
            .get_mut(self.scope_id.index())
            .ok_or(ArenaHandleError::InvalidScope(self.scope_id))?;
        scope.uses_star_imports = Flag::Raised;
        Ok(())
    }

    /// Borrow one binding by `BindingId`, failing loudly on an invalid handle.
    #[inline]
    pub(super) fn binding(&self, id: BindingId) -> Result<&ArenaBinding, ArenaHandleError> {
        self.bindings
            .get(id.index())
            .ok_or(ArenaHandleError::InvalidBinding(id))
    }

    /// Return the lexical scope kind for `id`, failing loudly on an invalid handle.
    #[inline]
    pub(super) fn scope_kind(&self, id: ScopeId) -> Result<ArenaScopeKind, ArenaHandleError> {
        self.scopes
            .get(id.index())
            .map(|scope| scope.kind)
            .ok_or(ArenaHandleError::InvalidScope(id))
    }

    /// Current active scope metadata, failing loudly if `scope_id` is invalid.
    #[inline]
    pub(super) fn current_scope_kind(&self) -> Result<ArenaScopeKind, ArenaHandleError> {
        self.scope_kind(self.scope_id)
    }

    /// Look up the latest binding for `name` directly in `scope_id`, failing loudly on invalid handles.
    #[inline]
    pub(super) fn scope_get(
        &self,
        scope_id: ScopeId,
        name: &str,
    ) -> Result<OptBinding, ArenaHandleError> {
        if self.scopes.get(scope_id.index()).is_none() {
            return Err(ArenaHandleError::InvalidScope(scope_id));
        }
        match self.name_table.get(&(scope_id, name)) {
            Some(&hidx) => {
                let Ok(pos) = usize::try_from(hidx.0) else {
                    return Err(ArenaHandleError::InvalidHead(hidx.0));
                };
                let entry = self
                    .scope_heads
                    .get(pos)
                    .ok_or(ArenaHandleError::InvalidHead(hidx.0))?;
                Ok(OptBinding::Some(entry.head))
            }
            None => Ok(OptBinding::None),
        }
    }

    /// Whether `scope_id` contains a `global name` declaration in its own body, failing loudly on invalid handles.
    pub(super) fn scope_has_global(
        &self,
        scope_id: ScopeId,
        name: &str,
    ) -> Result<Flag, ArenaHandleError> {
        let scope = self
            .scopes
            .get(scope_id.index())
            .ok_or(ArenaHandleError::InvalidScope(scope_id))?;
        if scope.globals_len == 0 {
            return Ok(Flag::Lowered);
        }
        let start = usize::try_from(scope.globals_start).unwrap_or(0);
        let len = usize::try_from(scope.globals_len).unwrap_or(0);
        if self
            .scope_globals
            .get(start..start.saturating_add(len))
            .is_some_and(|decls| decls.iter().any(|decl| decl.name == name))
        {
            Ok(Flag::Raised)
        } else {
            Ok(Flag::Lowered)
        }
    }

    /// Append a new binding to the flat arena and return its `BindingId`.
    #[inline]
    pub(super) fn push_binding(
        &mut self,
        range: TextRange,
        kind: ArenaBindingKind,
        flags: BindingFlags,
        qual_prefix: QualPrefix,
        import_module: OptIdent<'ast>,
        import_last_segment: OptIdent<'ast>,
    ) -> BindingId {
        let raw = u32::try_from(self.bindings.len()).unwrap_or(u32::MAX);
        let id = BindingId::from_u32(raw);
        self.bindings.push(ArenaBinding {
            range,
            scope: self.scope_id,
            kind,
            flags,
            branch: self.branch_id,
            shadowed_in_scope: OptBinding::None,
            all_reads: 0,
            value_reads: 0,
            extra_writes: 0,
            qual_prefix,
            decl_node: SemanticAnchor::Absent,
        });
        if let OptIdent::Some(module) = import_module {
            self.import_meta.extend([(
                id,
                ImportMeta {
                    module,
                    last_segment: import_last_segment,
                },
            )]);
        }
        id
    }

    /// Bind `bid` under `name` inside `scope_id`, returning any prior shadowed binding in that scope.
    pub(super) fn scope_add(
        &mut self,
        scope_id: ScopeId,
        name: &'ast str,
        bid: BindingId,
    ) -> Result<OptBinding, ArenaHandleError> {
        use std::collections::hash_map::Entry;
        if self.scopes.get(scope_id.index()).is_none() {
            return Err(ArenaHandleError::InvalidScope(scope_id));
        }
        if self.bindings.get(bid.index()).is_none() {
            return Err(ArenaHandleError::InvalidBinding(bid));
        }
        match self.name_table.entry((scope_id, name)) {
            Entry::Occupied(occ) => {
                let raw_head = occ.get().0;
                let Ok(pos) = usize::try_from(raw_head) else {
                    return Err(ArenaHandleError::InvalidHead(raw_head));
                };
                let entry = self
                    .scope_heads
                    .get_mut(pos)
                    .ok_or(ArenaHandleError::InvalidHead(raw_head))?;
                let prev = entry.head;
                entry.head = bid;
                let binding = self
                    .bindings
                    .get_mut(bid.index())
                    .ok_or(ArenaHandleError::InvalidBinding(bid))?;
                binding.shadowed_in_scope = OptBinding::Some(prev);
                Ok(OptBinding::Some(prev))
            }
            Entry::Vacant(vac) => {
                let hidx = HeadIdx(u32::try_from(self.scope_heads.len()).unwrap_or(u32::MAX));
                let scope = self
                    .scopes
                    .get_mut(scope_id.index())
                    .ok_or(ArenaHandleError::InvalidScope(scope_id))?;
                let prev_head = scope.head_list;
                self.scope_heads.push(ScopeHead {
                    name,
                    head: bid,
                    next: prev_head,
                });
                scope.head_list = OptHeadIdx::Some(hidx);
                let inserted = vac.insert(hidx);
                debug_assert_eq!(
                    *inserted, hidx,
                    "vacant scope head entry matches inserted index"
                );
                Ok(OptBinding::None)
            }
        }
    }

    /// Record the canonical AST node anchor for `bid`, failing loudly on an invalid handle.
    #[inline]
    pub(super) fn set_binding_node(
        &mut self,
        bid: BindingId,
        anchor: SemanticAnchor,
    ) -> Result<(), ArenaHandleError> {
        let binding = self
            .bindings
            .get_mut(bid.index())
            .ok_or(ArenaHandleError::InvalidBinding(bid))?;
        binding.decl_node = anchor;
        Ok(())
    }

    /// Record a runtime `Load` reference to `bid`, failing loudly on an invalid handle.
    #[inline]
    pub(super) fn add_ref_load(&mut self, bid: BindingId) -> Result<(), ArenaHandleError> {
        let binding = self
            .bindings
            .get_mut(bid.index())
            .ok_or(ArenaHandleError::InvalidBinding(bid))?;
        binding.all_reads = binding.all_reads.saturating_add(1);
        binding.value_reads = binding.value_reads.saturating_add(1);
        Ok(())
    }

    /// Record a `Del` reference to `bid` (counts toward `all_reads` only), failing loudly on an invalid handle.
    #[inline]
    pub(super) fn add_ref_del(&mut self, bid: BindingId) -> Result<(), ArenaHandleError> {
        let binding = self
            .bindings
            .get_mut(bid.index())
            .ok_or(ArenaHandleError::InvalidBinding(bid))?;
        binding.all_reads = binding.all_reads.saturating_add(1);
        Ok(())
    }

    /// Subtract one pre-hoist outer load reference when `CPython` local hoisting reassigns a read.
    #[inline]
    pub(super) fn suppress_load(&mut self, bid: BindingId) -> Result<(), ArenaHandleError> {
        let binding = self
            .bindings
            .get_mut(bid.index())
            .ok_or(ArenaHandleError::InvalidBinding(bid))?;
        binding.all_reads = binding.all_reads.saturating_sub(1);
        binding.value_reads = binding.value_reads.saturating_sub(1);
        Ok(())
    }

    /// Record an in-place augmented-assignment write on `bid`, failing loudly on an invalid handle.
    #[inline]
    pub(super) fn add_extra_write(&mut self, bid: BindingId) -> Result<(), ArenaHandleError> {
        let binding = self
            .bindings
            .get_mut(bid.index())
            .ok_or(ArenaHandleError::InvalidBinding(bid))?;
        binding.extra_writes = binding.extra_writes.saturating_add(1);
        Ok(())
    }

    /// Iterate ancestor scope IDs starting from `scope_id` up to `ScopeId::global()`.
    #[inline]
    pub(super) fn ancestor_ids(&self, scope_id: ScopeId) -> impl Iterator<Item = ScopeId> + '_ {
        core::iter::successors(Some(scope_id), |&sid| {
            let scope = self.scopes.get(sid.index())?;
            match scope.parent {
                OptScopeId::Some(parent) => Some(parent),
                OptScopeId::None => None,
            }
        })
    }

    /// Iterate all shadowed bindings in the same scope starting from `head_bid` (inclusive).
    #[inline]
    pub(super) fn shadowed_bindings(
        &self,
        head_bid: BindingId,
    ) -> impl Iterator<Item = BindingId> + '_ {
        core::iter::successors(Some(head_bid), |&bid| {
            let binding = self.bindings.get(bid.index())?;
            match binding.shadowed_in_scope {
                OptBinding::Some(prev) => Some(prev),
                OptBinding::None => None,
            }
        })
    }

    /// Iterate all unique `(name, head_bid)` pairs declared in `scope_id`.
    #[inline]
    pub(super) fn scope_bindings(
        &self,
        scope_id: ScopeId,
    ) -> impl Iterator<Item = (&'ast str, BindingId)> + '_ {
        let first = match self.scopes.get(scope_id.index()) {
            Some(scope) => scope.head_list,
            None => OptHeadIdx::None,
        };
        core::iter::successors(
            match first {
                OptHeadIdx::Some(hidx) => self
                    .scope_heads
                    .get(usize::try_from(hidx.0).unwrap_or(usize::MAX)),
                OptHeadIdx::None => None,
            },
            |entry| match entry.next {
                OptHeadIdx::Some(next) => self
                    .scope_heads
                    .get(usize::try_from(next.0).unwrap_or(usize::MAX)),
                OptHeadIdx::None => None,
            },
        )
        .map(|entry| (entry.name, entry.head))
    }

    /// Whether `name` is a version-appropriate Python builtin or magic global.
    #[inline]
    pub(super) fn is_builtin_name(&self, name: IdentSlice<'_>) -> Flag {
        is_builtin_name(name, self.target_version, self.source_type)
    }

    /// Whether deferred annotations are active (PEP 563 `from __future__ import annotations` or `.pyi`).
    #[inline]
    pub(super) const fn future_annotations_or_stub(&self) -> Flag {
        if self
            .flags
            .intersects(SemanticModelFlags::FUTURE_ANNOTATIONS_OR_STUB)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Whether currently visiting inside a typing-only annotation.
    #[inline]
    pub(super) const fn in_typing_only_annotation(&self) -> Flag {
        if self
            .flags
            .intersects(SemanticModelFlags::TYPING_ONLY_ANNOTATION)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Whether currently visiting a `.pyi` stub file.
    #[inline]
    pub(super) const fn in_stub_file(&self) -> Flag {
        if self.flags.intersects(SemanticModelFlags::STUB_FILE) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Whether currently resolving inside a forward-reference annotation context.
    #[inline]
    pub(super) const fn in_forward_reference(&self) -> Flag {
        if self
            .flags
            .intersects(SemanticModelFlags::STRING_TYPE_DEFINITION)
            || (self
                .flags
                .intersects(SemanticModelFlags::FUTURE_TYPE_DEFINITION)
                && self
                    .flags
                    .intersects(SemanticModelFlags::TYPING_ONLY_ANNOTATION))
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}
