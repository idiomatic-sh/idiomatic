//! Pure-AST iterative lexical/binding redeclaration checker matching Oxc early syntax semantics.
//!
//! Uses `oxc_syntax::symbol::SymbolFlags` directly over an explicit flat scope stack without
//! constructing `oxc_semantic`, `Scoping`, `AstNodes`, or a `ControlFlowGraph`.

use super::super::schemas;
use super::early_syntax_mod_inst::{BindingPatIter, ModuleInstCache};
use oxc_ast::ast::{BindingIdentifier, BindingPattern, Class, Function, VariableDeclaration};
use oxc_span::{SourceType, Span};
use oxc_syntax::symbol::SymbolFlags;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::connection::errors::WalkError;
use ryo_language::{ByteSpan, Flag};

/// Upper bound on retained cleanup-trail capacity after draining an exited var scope.
const CLEANUP_RETAIN_CAP: usize = 256_usize;

/// Strictness context carried in iterative early-syntax traversal tasks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ScriptStrictness {
    /// Non-strict script code.
    Sloppy,
    /// Strict-mode JavaScript or module/class body.
    Strict,
}

/// Lexical scope category tracked by `RedeclTracker`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ScopeKind {
    /// Top-level non-module script scope.
    TopScript,
    /// Top-level ES module scope.
    TopModule,
    /// Function, method, or arrow body scope (var boundary).
    Function,
    /// Class `static { ... }` initialization block scope (var boundary).
    StaticBlock,
    /// TypeScript `namespace` / `module` / `global` block scope (var boundary).
    TsModule,
    /// Ordinary block, `switch`, `for`, or class scope (lexical boundary only).
    Block,
    /// `catch (e) { ... }` scope shared between catch parameter and catch block body.
    Catch,
}

impl ScopeKind {
    /// Whether `var` declarations stop hoisting at this scope boundary.
    #[inline]
    const fn is_var(self) -> Flag {
        if matches!(
            self,
            Self::TopScript | Self::TopModule | Self::Function | Self::StaticBlock | Self::TsModule
        ) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Monotonically increasing preorder scope entry sequence within one file.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub(super) struct ScopeSeq(u32);

/// Active stack depth of a scope frame (`0` for the program root).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
struct ScopeDepth(u32);

/// Stack slot index into `RedeclTracker::scopes`.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
struct ScopeSlot(usize);

/// Undo-trail slice start index inside `RedeclTracker` cleanup buffers.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct TrailPos(usize);

/// Index into `RedeclTracker::active_lex_nodes`.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct ActiveLexIdx(u32);

/// Borrowed identifier text participating in lexical/var redeclaration tracking.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct IdentName<'a>(pub(super) &'a str);

/// Composite binding-table key pairing a scope sequence with an identifier name.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct ScopeBindingKey<'a> {
    /// Scope entry sequence owning the binding.
    seq: ScopeSeq,
    /// Declared identifier name.
    name: IdentName<'a>,
}

/// Stack slot and frame of the nearest enclosing `var` scope.
#[derive(Clone, Copy)]
struct VarScopeEntry {
    /// Stack slot index into `RedeclTracker::scopes`.
    idx: ScopeSlot,
    /// Enclosing `var`-boundary scope frame.
    frame: ScopeFrame,
}

/// One active lexical scope frame on `RedeclTracker::scopes`.
#[derive(Clone, Copy)]
pub(super) struct ScopeFrame {
    /// Monotonically increasing preorder scope entry sequence within one file.
    enter_seq: ScopeSeq,
    /// Active stack depth of this scope frame (`0` for the program root).
    depth: ScopeDepth,
    /// Lexical vs var-boundary classification.
    pub(super) kind: ScopeKind,
    /// Strictness active inside this scope.
    strict: ScriptStrictness,
    /// Start index in `RedeclTracker::cleanup` for bindings inserted since entering this scope.
    cleanup_start: TrailPos,
    /// Start index in `RedeclTracker::active_lex_nodes` for entries pushed in this scope.
    lex_cleanup_start: TrailPos,
    /// Start index in `RedeclTracker::hoisted_cleanup` for `hoisted_vars` keys inserted in this scope.
    hoisted_cleanup_start: TrailPos,
}

/// Accumulated symbol flags and first declaration span for one `(scope_id, name)` binding.
#[derive(Clone, Copy)]
pub(super) struct BindingRecord {
    /// Union of Oxc `SymbolFlags` declared for this name in this scope.
    pub(super) flags: SymbolFlags,
    /// First declaration span reported on redeclaration.
    pub(super) span: Span,
}

/// Outcome of looking up an existing binding record in one scope frame.
#[derive(Clone, Copy)]
pub(super) enum BindingLookup {
    /// No binding exists for that name in this scope.
    Absent,
    /// Existing binding record in this scope.
    Found(BindingRecord),
}

/// Link to a shadowed lexical binding of the same name in an enclosing non-var block.
#[derive(Clone, Copy)]
enum ActiveLexPrev {
    /// No shadowed lexical binding exists for this name.
    None,
    /// Index into `RedeclTracker::active_lex_nodes` of the shadowed outer binding.
    Node(ActiveLexIdx),
}

/// Active non-var lexical binding node stored in a flat intrusive slab for O(1) `var` checks.
#[derive(Clone, Copy)]
struct ActiveLexNode<'a> {
    /// Identifier name for restoring `active_lex_top` on scope exit.
    name: IdentName<'a>,
    /// Scope stack depth at which this lexical binding was declared.
    depth: ScopeDepth,
    /// First declaration span reported when a nested `var` collides with this binding.
    span: Span,
    /// Previous active lexical node for `name`, if any.
    prev: ActiveLexPrev,
}

/// Latest `var` hoisting record per `(var_scope_id, name)` for O(1) block-lexical conflict checks.
#[derive(Clone, Copy)]
struct HoistedVarRecord {
    /// Maximum preorder `enter_seq` among scopes inside `var_scope_id` that declared `var name`.
    max_enter_seq: ScopeSeq,
    /// Declaration span of the `var` at `max_enter_seq`.
    span: Span,
}

/// Flat-stack O(N) redeclaration tracker operating purely on the live Oxc AST.
pub(super) struct RedeclTracker<'a, 'out> {
    /// Source dialect (`is_typescript`, `is_module`).
    source_type: SourceType,
    /// Next preorder `enter_seq` to assign.
    next_enter_seq: ScopeSeq,
    /// Active nested lexical scope frames (index 0 is always the program root scope).
    scopes: Vec<ScopeFrame>,
    /// Indices into `scopes` of active enclosing `var` boundaries (O(1) nearest var scope lookup).
    var_scopes: Vec<ScopeSlot>,
    /// Active bindings keyed by `(scope_enter_seq, identifier_name)`.
    bindings: FxHashMap<ScopeBindingKey<'a>, BindingRecord>,
    /// Index of the innermost active lexical binding per name in `active_lex_nodes`.
    active_lex_top: FxHashMap<IdentName<'a>, ActiveLexIdx>,
    /// Flat intrusive stack of open non-var lexical bindings (also serves as the scope undo trail).
    active_lex_nodes: Vec<ActiveLexNode<'a>>,
    /// Max preorder `enter_seq` per `(var_scope_id, name)` for O(1) `{ { var x; } let x; }` checks.
    hoisted_vars: FxHashMap<ScopeBindingKey<'a>, HoistedVarRecord>,
    /// Undo trail of `(scope_enter_seq, name)` keys inserted inside non-root scopes.
    cleanup: Vec<ScopeBindingKey<'a>>,
    /// Undo trail of `(var_scope_id, name)` keys inserted into `hoisted_vars` in non-root var scopes.
    hoisted_cleanup: Vec<ScopeBindingKey<'a>>,
    /// Memoized `TSModuleDeclaration` value-instantiation cache keyed by arena address (O(N) total).
    pub(super) module_instantiated: ModuleInstCache,
    /// Output diagnostic byte spans.
    pub(super) out: &'out mut Vec<ByteSpan>,
}

impl<'a, 'out> RedeclTracker<'a, 'out> {
    /// Whether `flags` declared in a non-var block scope forbids a nested `var` of the same name.
    #[inline]
    fn blocks_nested_var(&self, flags: SymbolFlags) -> Flag {
        if flags.intersects(SymbolFlags::FunctionScopedVariableExcludes)
            || (!self.source_type.is_typescript() && flags.intersects(SymbolFlags::Function))
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Construct a new tracker initialized with the program root scope.
    pub(super) fn new(
        source_type: SourceType,
        root_strict: ScriptStrictness,
        out: &'out mut Vec<ByteSpan>,
    ) -> Self {
        let root_kind = if source_type.is_module() {
            ScopeKind::TopModule
        } else {
            ScopeKind::TopScript
        };
        let mut scopes = Vec::with_capacity(16);
        scopes.push(ScopeFrame {
            enter_seq: ScopeSeq(0),
            depth: ScopeDepth(0),
            kind: root_kind,
            strict: root_strict,
            cleanup_start: TrailPos(0),
            lex_cleanup_start: TrailPos(0),
            hoisted_cleanup_start: TrailPos(0),
        });
        let mut var_scopes = Vec::with_capacity(8);
        var_scopes.push(ScopeSlot(0));
        Self {
            source_type,
            next_enter_seq: ScopeSeq(1),
            scopes,
            var_scopes,
            bindings: FxHashMap::with_hasher(FxBuildHasher),
            active_lex_top: FxHashMap::with_hasher(FxBuildHasher),
            active_lex_nodes: Vec::new(),
            hoisted_vars: FxHashMap::with_hasher(FxBuildHasher),
            cleanup: Vec::new(),
            hoisted_cleanup: Vec::new(),
            module_instantiated: ModuleInstCache::empty(),
            out,
        }
    }

    /// Push one diagnostic `ByteSpan` onto the tracker's output buffer.
    #[inline]
    pub(super) fn push_diag_span(&mut self, span: Span) {
        self.out.push(schemas::byte_span(span));
    }

    /// Push one diagnostic `ByteSpan` directly onto the tracker's output buffer.
    #[inline]
    pub(super) fn push_byte_span(&mut self, span: ByteSpan) {
        self.out.push(span);
    }

    /// Push a nested lexical or var scope frame onto the stack.
    #[inline]
    pub(super) fn enter_scope(
        &mut self,
        kind: ScopeKind,
        strict: ScriptStrictness,
    ) -> Result<(), WalkError> {
        let enter_seq = self.next_enter_seq;
        self.next_enter_seq = ScopeSeq(enter_seq.0.checked_add(1).ok_or(WalkError::Library)?);
        let depth_idx = ScopeSlot(self.scopes.len());
        let Ok(depth) = u32::try_from(depth_idx.0) else {
            return Err(WalkError::Library);
        };
        if kind.is_var() == Flag::Raised {
            self.var_scopes.push(depth_idx);
        }
        self.scopes.push(ScopeFrame {
            enter_seq,
            depth: ScopeDepth(depth),
            kind,
            strict,
            cleanup_start: TrailPos(self.cleanup.len()),
            lex_cleanup_start: TrailPos(self.active_lex_nodes.len()),
            hoisted_cleanup_start: TrailPos(self.hoisted_cleanup.len()),
        });
        Ok(())
    }

    /// Pop the innermost scope frame and release exited lexical/var-scope state.
    #[inline]
    pub(super) fn pop_scope(&mut self) -> Result<(), WalkError> {
        if self.scopes.len() <= 1 {
            return Err(WalkError::Library);
        }
        let frame = self.scopes.pop().ok_or(WalkError::Library)?;
        for node in self
            .active_lex_nodes
            .drain(frame.lex_cleanup_start.0..)
            .rev()
        {
            match node.prev {
                ActiveLexPrev::Node(prev_idx) => {
                    self.active_lex_top.extend([(node.name, prev_idx)]);
                }
                ActiveLexPrev::None => if self.active_lex_top.remove(&node.name).is_some() {},
            }
        }
        if self.active_lex_nodes.is_empty() && self.active_lex_nodes.capacity() > CLEANUP_RETAIN_CAP
        {
            self.active_lex_nodes.shrink_to(CLEANUP_RETAIN_CAP);
        }
        if frame.kind.is_var() == Flag::Raised {
            let popped_var = self.var_scopes.pop().ok_or(WalkError::Library)?;
            if popped_var.0 != self.scopes.len() {
                return Err(WalkError::Library);
            }
            for key in self.cleanup.drain(frame.cleanup_start.0..) {
                if self.bindings.remove(&key).is_some() {}
            }
            if self.cleanup.is_empty() && self.cleanup.capacity() > CLEANUP_RETAIN_CAP {
                self.cleanup.shrink_to(CLEANUP_RETAIN_CAP);
            }
            for key in self.hoisted_cleanup.drain(frame.hoisted_cleanup_start.0..) {
                if self.hoisted_vars.remove(&key).is_some() {}
            }
            if self.hoisted_cleanup.is_empty()
                && self.hoisted_cleanup.capacity() > CLEANUP_RETAIN_CAP
            {
                self.hoisted_cleanup.shrink_to(CLEANUP_RETAIN_CAP);
            }
        }
        Ok(())
    }

    /// Source dialect active for this tracker.
    #[inline]
    pub(super) const fn source_type(&self) -> SourceType {
        self.source_type
    }

    /// Look up an existing binding record in `scope`.
    #[inline]
    pub(super) fn binding_in(&self, scope: ScopeFrame, name: IdentName<'a>) -> BindingLookup {
        let key = ScopeBindingKey {
            seq: scope.enter_seq,
            name,
        };
        match self.bindings.get(&key).copied() {
            Some(record) => BindingLookup::Found(record),
            None => BindingLookup::Absent,
        }
    }

    /// Current innermost active scope frame.
    #[inline]
    pub(super) fn current(&self) -> Result<ScopeFrame, WalkError> {
        self.scopes.last().copied().ok_or(WalkError::Library)
    }

    /// Stack index and frame of the innermost enclosing `var` scope in O(1) time.
    #[inline]
    fn nearest_var_scope(&self) -> Result<VarScopeEntry, WalkError> {
        let idx = self.var_scopes.last().copied().ok_or(WalkError::Library)?;
        let frame = self.scopes.get(idx.0).copied().ok_or(WalkError::Library)?;
        Ok(VarScopeEntry { idx, frame })
    }

    /// Record or merge `(includes, span)` into `(scope.enter_seq, name)` and update `active_lex`.
    pub(super) fn record(
        &mut self,
        scope: ScopeFrame,
        name: IdentName<'a>,
        includes: SymbolFlags,
        span: Span,
    ) {
        let key = ScopeBindingKey {
            seq: scope.enter_seq,
            name,
        };
        if let Some(existing) = self.bindings.get_mut(&key) {
            existing.flags |= includes;
        } else {
            self.bindings.extend([(
                key,
                BindingRecord {
                    flags: includes,
                    span,
                },
            )]);
            if scope.enter_seq.0 != 0 {
                self.cleanup.push(key);
            }
        }
        if scope.kind.is_var() == Flag::Lowered && self.blocks_nested_var(includes) == Flag::Raised
        {
            let existing_top = self.active_lex_top.get(&name).copied();
            let already_in_scope = existing_top.is_some_and(|idx| {
                usize::try_from(idx.0).is_ok_and(|slot| {
                    self.active_lex_nodes
                        .get(slot)
                        .is_some_and(|node| node.depth == scope.depth)
                })
            });
            if !already_in_scope && let Ok(new_idx) = u32::try_from(self.active_lex_nodes.len()) {
                let prev = match existing_top {
                    Some(prev_idx) => ActiveLexPrev::Node(prev_idx),
                    None => ActiveLexPrev::None,
                };
                self.active_lex_nodes.push(ActiveLexNode {
                    name,
                    depth: scope.depth,
                    span,
                    prev,
                });
                self.active_lex_top.extend([(name, ActiveLexIdx(new_idx))]);
            }
        }
    }

    /// Check O(1) whether an earlier nested `var` inside `scope`'s subtree conflicts with `name`.
    fn check_hoisted_var_conflict(
        &mut self,
        scope: ScopeFrame,
        name: IdentName<'a>,
    ) -> Result<(), WalkError> {
        if scope.kind.is_var() == Flag::Raised {
            return Ok(());
        }
        let var_entry = self.nearest_var_scope()?;
        let key = ScopeBindingKey {
            seq: var_entry.frame.enter_seq,
            name,
        };
        if let Some(&hoisted) = self.hoisted_vars.get(&key)
            && hoisted.max_enter_seq >= scope.enter_seq
        {
            self.out.push(schemas::byte_span(hoisted.span));
        }
        Ok(())
    }

    /// Declare one symbol in `scope`, emitting a diagnostic if existing flags intersect `excludes`.
    pub(super) fn declare_on_scope(
        &mut self,
        scope: ScopeFrame,
        name: IdentName<'a>,
        span: Span,
        includes: SymbolFlags,
        excludes: SymbolFlags,
    ) -> Result<(), WalkError> {
        if excludes.intersects(SymbolFlags::FunctionScopedVariable) {
            self.check_hoisted_var_conflict(scope, name)?;
        }
        let key = ScopeBindingKey {
            seq: scope.enter_seq,
            name,
        };
        if let Some(&prev) = self.bindings.get(&key)
            && prev.flags.intersects(excludes)
        {
            self.out.push(schemas::byte_span(prev.span));
        }
        self.record(scope, name, includes, span);
        Ok(())
    }

    /// Check JS-module import/value collision on the top-level module scope.
    pub(super) fn check_js_module_import_conflict(
        &mut self,
        scope: ScopeFrame,
        name: IdentName<'a>,
    ) {
        let key = ScopeBindingKey {
            seq: scope.enter_seq,
            name,
        };
        if self.source_type.is_module()
            && !self.source_type.is_typescript()
            && scope.kind == ScopeKind::TopModule
            && let Some(&prev) = self.bindings.get(&key)
            && prev.flags.intersects(SymbolFlags::Import)
        {
            self.out.push(schemas::byte_span(prev.span));
        }
    }

    /// Hoist one `var` binding into `target` in O(1) time without walking intermediate blocks.
    fn hoist_var_ident(
        &mut self,
        target: VarScopeEntry,
        current: ScopeFrame,
        ident: &'a BindingIdentifier<'a>,
        includes: SymbolFlags,
    ) -> Result<(), WalkError> {
        let is_ts = self.source_type.is_typescript();
        let is_module = self.source_type.is_module();
        let excludes = SymbolFlags::FunctionScopedVariableExcludes;
        let name = IdentName(ident.name.as_str());
        if let Some(&top_idx) = self.active_lex_top.get(&name)
            && let Ok(slot) = usize::try_from(top_idx.0)
            && let Some(top) = self.active_lex_nodes.get(slot)
            && usize::try_from(top.depth.0).is_ok_and(|depth| depth > target.idx.0)
        {
            self.out.push(schemas::byte_span(top.span));
        }
        let target_key = ScopeBindingKey {
            seq: target.frame.enter_seq,
            name,
        };
        if current.enter_seq != target.frame.enter_seq {
            if let Some(existing) = self.hoisted_vars.get_mut(&target_key) {
                if current.enter_seq > existing.max_enter_seq {
                    existing.max_enter_seq = current.enter_seq;
                    existing.span = ident.span;
                }
            } else {
                self.hoisted_vars.extend([(
                    target_key,
                    HoistedVarRecord {
                        max_enter_seq: current.enter_seq,
                        span: ident.span,
                    },
                )]);
                if target.frame.enter_seq.0 != 0 {
                    self.hoisted_cleanup.push(target_key);
                }
            }
        }
        self.check_js_module_import_conflict(target.frame, name);
        if !is_ts
            && is_module
            && target.frame.kind == ScopeKind::TopModule
            && let Some(&prev) = self.bindings.get(&target_key)
            && prev.flags.intersects(SymbolFlags::Function)
        {
            self.out.push(schemas::byte_span(prev.span));
        }
        self.declare_on_scope(target.frame, name, ident.span, includes, excludes)
    }

    /// Bind all lexical identifiers inside one declarator pattern in `current`.
    fn bind_lexical_pat(
        &mut self,
        current: ScopeFrame,
        pat: &'a BindingPattern<'a>,
        includes: SymbolFlags,
    ) -> Result<(), WalkError> {
        for ident in BindingPatIter::new(pat) {
            let name = IdentName(ident.name.as_str());
            self.check_js_module_import_conflict(current, name);
            self.declare_on_scope(
                current,
                name,
                ident.span,
                includes,
                SymbolFlags::BlockScopedVariableExcludes,
            )?;
        }
        Ok(())
    }

    /// Hoist all `var` identifiers inside one declarator pattern into `target`.
    fn bind_var_pat(
        &mut self,
        target: VarScopeEntry,
        current: ScopeFrame,
        pat: &'a BindingPattern<'a>,
        includes: SymbolFlags,
    ) -> Result<(), WalkError> {
        for ident in BindingPatIter::new(pat) {
            self.hoist_var_ident(target, current, ident, includes)?;
        }
        Ok(())
    }

    /// Bind all declarators in a `VariableDeclaration` (`let`/`const`/`using`/`await using`/`var`).
    pub(super) fn bind_var_decl(
        &mut self,
        var_decl: &'a VariableDeclaration<'a>,
    ) -> Result<(), WalkError> {
        let mut includes = if var_decl.kind.is_lexical() {
            if var_decl.kind.is_const() {
                SymbolFlags::BlockScopedVariable | SymbolFlags::ConstVariable
            } else {
                SymbolFlags::BlockScopedVariable
            }
        } else {
            SymbolFlags::FunctionScopedVariable
        };
        if var_decl.declare {
            includes |= SymbolFlags::Ambient;
        }
        let current = self.current()?;
        if var_decl.kind.is_lexical() {
            for decl in &var_decl.declarations {
                self.bind_lexical_pat(current, &decl.id, includes)?;
            }
            return Ok(());
        }
        let target = self.nearest_var_scope()?;
        for decl in &var_decl.declarations {
            self.bind_var_pat(target, current, &decl.id, includes)?;
        }
        Ok(())
    }

    /// Compute the `SymbolFlags` bitset for one `FunctionDeclaration`.
    fn function_decl_flags(func: &Function<'_>) -> SymbolFlags {
        let mut includes = SymbolFlags::Function;
        if func.declare {
            includes |= SymbolFlags::Ambient;
        }
        if func.r#async || func.generator {
            includes |= SymbolFlags::AsyncOrGeneratorFunction;
        }
        includes
    }

    /// Record Annex B.3.2.1 implicit var-scope hoisting for a sloppy-mode block function.
    fn record_sloppy_block_function(
        &mut self,
        func: &'a Function<'a>,
        scope: ScopeFrame,
        name: IdentName<'a>,
        span: Span,
        includes: SymbolFlags,
    ) -> Result<(), WalkError> {
        self.record(scope, name, includes, span);
        if !func.r#async
            && !func.generator
            && scope.kind.is_var() == Flag::Lowered
            && scope.strict == ScriptStrictness::Sloppy
        {
            let target = self.nearest_var_scope()?;
            let key = ScopeBindingKey {
                seq: target.frame.enter_seq,
                name,
            };
            if !self.bindings.contains_key(&key) {
                self.record(target.frame, name, includes, span);
            }
        }
        Ok(())
    }

    /// Bind a `FunctionDeclaration` that is the direct consequent or alternate of an `IfStatement`.
    pub(super) fn bind_if_branch_function_decl(
        &mut self,
        func: &'a Function<'a>,
    ) -> Result<(), WalkError> {
        let Some(ident) = &func.id else {
            return Ok(());
        };
        let scope = self.current()?;
        if !self.source_type.is_typescript() && scope.strict == ScriptStrictness::Sloppy {
            let includes = Self::function_decl_flags(func);
            return self.record_sloppy_block_function(
                func,
                scope,
                IdentName(ident.name.as_str()),
                ident.span,
                includes,
            );
        }
        self.bind_function_decl(func)
    }

    /// Bind a `FunctionDeclaration`'s name in the current scope following Oxc JS/TS rules.
    pub(super) fn bind_function_decl(&mut self, func: &'a Function<'a>) -> Result<(), WalkError> {
        let Some(ident) = &func.id else {
            return Ok(());
        };
        let scope = self.current()?;
        let is_ts = self.source_type.is_typescript();
        let is_module = self.source_type.is_module();
        let name = IdentName(ident.name.as_str());
        let includes = Self::function_decl_flags(func);
        if is_ts {
            return self.declare_on_scope(
                scope,
                name,
                ident.span,
                includes,
                SymbolFlags::FunctionExcludes,
            );
        }
        self.check_js_module_import_conflict(scope, name);
        self.check_hoisted_var_conflict(scope, name)?;
        let base_excludes = SymbolFlags::FunctionExcludes - SymbolFlags::FunctionScopedVariable;
        let key = ScopeBindingKey {
            seq: scope.enter_seq,
            name,
        };
        if let Some(&prev) = self.bindings.get(&key) {
            if prev.flags.intersects(base_excludes) {
                self.out.push(schemas::byte_span(prev.span));
            } else {
                let allowed_in_var_scope = prev
                    .flags
                    .intersects(SymbolFlags::FunctionScopedVariable | SymbolFlags::Function)
                    && (matches!(scope.kind, ScopeKind::Function | ScopeKind::StaticBlock)
                        || (!is_module && scope.kind == ScopeKind::TopScript));
                let allowed_annex_b = scope.strict == ScriptStrictness::Sloppy
                    && !func.r#async
                    && !func.generator
                    && prev.flags.intersects(SymbolFlags::Function)
                    && !prev.flags.intersects(SymbolFlags::AsyncOrGeneratorFunction);
                if !allowed_in_var_scope && !allowed_annex_b {
                    self.out.push(schemas::byte_span(prev.span));
                }
            }
        }
        self.record_sloppy_block_function(func, scope, name, ident.span, includes)
    }

    /// Bind a `ClassDeclaration`'s name in the current scope following Oxc JS/TS rules.
    pub(super) fn bind_class_decl(&mut self, class: &'a Class<'a>) -> Result<(), WalkError> {
        let Some(ident) = &class.id else {
            return Ok(());
        };
        let scope = self.current()?;
        let name = IdentName(ident.name.as_str());
        let includes = if class.declare {
            SymbolFlags::Class | SymbolFlags::Ambient
        } else {
            SymbolFlags::Class
        };
        self.check_js_module_import_conflict(scope, name);
        let key = ScopeBindingKey {
            seq: scope.enter_seq,
            name,
        };
        if !self.source_type.is_typescript()
            && let Some(&prev) = self.bindings.get(&key)
            && prev.flags.intersects(SymbolFlags::Function)
        {
            self.out.push(schemas::byte_span(prev.span));
        }
        self.declare_on_scope(
            scope,
            name,
            ident.span,
            includes,
            SymbolFlags::ClassExcludes,
        )
    }
}
