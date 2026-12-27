//! Pure-AST iterative lexical/binding redeclaration checker matching Oxc early syntax semantics.
//!
//! Uses `oxc_syntax::symbol::SymbolFlags` directly over an explicit flat scope stack without
//! constructing `oxc_semantic`, `Scoping`, `AstNodes`, or a `ControlFlowGraph`.

use super::super::schemas;
use super::early_syntax_expr;
use oxc_ast::ast::{
    BindingIdentifier, BindingPattern, CatchParameter, Class, FormalParameterKind,
    FormalParameters, Function, ImportDeclaration, ImportDeclarationSpecifier, TSEnumDeclaration,
    TSImportEqualsDeclaration, TSInterfaceDeclaration, TSModuleDeclaration,
    TSModuleDeclarationName, TSTypeAliasDeclaration, VariableDeclaration,
};
use oxc_span::{SourceType, Span};
use oxc_syntax::symbol::SymbolFlags;
use rustc_hash::{FxBuildHasher, FxHashMap};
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

/// One active lexical scope frame on `RedeclTracker::scopes`.
#[derive(Clone, Copy)]
struct ScopeFrame {
    /// Monotonically increasing unique scope identifier within one file.
    id: u32,
    /// Lexical vs var-boundary classification.
    kind: ScopeKind,
    /// Strictness active inside this scope.
    strict: ScriptStrictness,
    /// Start index in `RedeclTracker::cleanup` for keys inserted since entering this scope.
    cleanup_start: usize,
}

/// Accumulated symbol flags and first declaration span for one `(scope_id, name)` binding.
#[derive(Clone, Copy)]
struct BindingRecord {
    /// Union of Oxc `SymbolFlags` declared for this name in this scope.
    flags: SymbolFlags,
    /// First declaration span reported on redeclaration.
    span: Span,
}

/// Flat-stack O(N) redeclaration tracker operating purely on the live Oxc AST.
pub(super) struct RedeclTracker<'a> {
    /// Source dialect (`is_typescript`, `is_module`).
    source_type: SourceType,
    /// Next unique scope id to assign.
    next_scope_id: u32,
    /// Active nested lexical scope frames (index 0 is always the program root scope).
    scopes: Vec<ScopeFrame>,
    /// Active bindings keyed by `(scope_id, identifier_name)`.
    bindings: FxHashMap<(u32, &'a str), BindingRecord>,
    /// Undo trail of `(scope_id, name)` keys inserted inside non-root scopes.
    cleanup: Vec<(u32, &'a str)>,
}

/// Iteratively invoke `on_ident` on every `BindingIdentifier` inside `pat`.
fn walk_binding_pattern<'a>(
    pat: &'a BindingPattern<'a>,
    mut on_ident: impl FnMut(&'a BindingIdentifier<'a>),
) {
    let mut stack = vec![pat];
    while let Some(cur) = stack.pop() {
        match cur {
            BindingPattern::BindingIdentifier(ident) => on_ident(ident),
            BindingPattern::AssignmentPattern(assign) => stack.push(&assign.left),
            BindingPattern::ObjectPattern(obj) => {
                if let Some(rest) = &obj.rest {
                    stack.push(&rest.argument);
                }
                stack.extend(obj.properties.iter().rev().map(|prop| &prop.value));
            }
            BindingPattern::ArrayPattern(arr) => {
                if let Some(rest) = &arr.rest {
                    stack.push(&rest.argument);
                }
                stack.extend(arr.elements.iter().rev().flatten());
            }
        }
    }
}

/// Whether `params` is an ECMAScript simple parameter list (no rest, defaults, or destructuring).
fn is_simple_parameter_list(params: &FormalParameters<'_>) -> Flag {
    if params.rest.is_some() {
        return Flag::Lowered;
    }
    if params.items.iter().all(|item| {
        item.initializer.is_none() && matches!(item.pattern, BindingPattern::BindingIdentifier(_))
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Check `FormalParameters` of a TypeScript overload/signature for duplicate parameter names.
pub(super) fn check_signature_params<'a>(
    params: &'a FormalParameters<'a>,
    out: &mut Vec<ByteSpan>,
) {
    if params.kind != FormalParameterKind::Signature || params.items.len() < 2 {
        return;
    }
    let mut seen: FxHashMap<&'a str, Span> = FxHashMap::with_hasher(FxBuildHasher);
    for item in &params.items {
        walk_binding_pattern(&item.pattern, |ident| {
            if let Some(prev) = seen.insert(ident.name.as_str(), ident.span) {
                out.push(schemas::byte_span(prev));
            }
        });
    }
    if let Some(rest) = &params.rest {
        walk_binding_pattern(&rest.rest.argument, |ident| {
            if let Some(prev) = seen.insert(ident.name.as_str(), ident.span) {
                out.push(schemas::byte_span(prev));
            }
        });
    }
}

impl<'a> RedeclTracker<'a> {
    /// Construct a new tracker initialized with the program root scope.
    pub(super) fn new(source_type: SourceType, root_strict: ScriptStrictness) -> Self {
        let root_kind = if source_type.is_module() {
            ScopeKind::TopModule
        } else {
            ScopeKind::TopScript
        };
        let mut scopes = Vec::with_capacity(16);
        scopes.push(ScopeFrame {
            id: 0,
            kind: root_kind,
            strict: root_strict,
            cleanup_start: 0,
        });
        Self {
            source_type,
            next_scope_id: 1,
            scopes,
            bindings: FxHashMap::with_hasher(FxBuildHasher),
            cleanup: Vec::new(),
        }
    }

    /// Push a nested lexical or var scope frame onto the stack.
    #[inline]
    pub(super) fn enter_scope(&mut self, kind: ScopeKind, strict: ScriptStrictness) {
        let id = self.next_scope_id;
        self.next_scope_id = self.next_scope_id.saturating_add(1);
        self.scopes.push(ScopeFrame {
            id,
            kind,
            strict,
            cleanup_start: self.cleanup.len(),
        });
    }

    /// Pop the innermost scope frame and release exited var-scope bindings to keep peak memory O(active).
    #[inline]
    pub(super) fn pop_scope(&mut self) {
        if let Some(frame) = self.scopes.pop()
            && frame.kind.is_var() == Flag::Raised
            && !self.scopes.is_empty()
        {
            for key in self.cleanup.drain(frame.cleanup_start..) {
                if let Some(BindingRecord { .. }) = self.bindings.remove(&key) {}
            }
            if self.cleanup.is_empty() && self.cleanup.capacity() > CLEANUP_RETAIN_CAP {
                self.cleanup.shrink_to(CLEANUP_RETAIN_CAP);
            }
        }
    }

    /// Current innermost active scope frame.
    #[inline]
    fn current(&self) -> ScopeFrame {
        self.scopes.last().copied().unwrap_or(ScopeFrame {
            id: 0,
            kind: ScopeKind::TopScript,
            strict: ScriptStrictness::Sloppy,
            cleanup_start: 0,
        })
    }

    /// Index of the innermost enclosing `var` scope in `self.scopes`.
    #[inline]
    fn nearest_var_scope_idx(&self) -> usize {
        self.scopes
            .iter()
            .enumerate()
            .rev()
            .find_map(|(idx, frame)| (frame.kind.is_var() == Flag::Raised).then_some(idx))
            .unwrap_or(0)
    }

    /// Record or merge `(includes, span)` into `(scope_id, name)`.
    fn record(&mut self, scope_id: u32, name: &'a str, includes: SymbolFlags, span: Span) {
        if let Some(existing) = self.bindings.get_mut(&(scope_id, name)) {
            existing.flags |= includes;
            return;
        }
        self.bindings.extend([(
            (scope_id, name),
            BindingRecord {
                flags: includes,
                span,
            },
        )]);
        if scope_id != 0 {
            self.cleanup.push((scope_id, name));
        }
    }

    /// Declare one symbol in `scope_id`, emitting a diagnostic if existing flags intersect `excludes`.
    fn declare_on_scope(
        &mut self,
        scope_id: u32,
        name: &'a str,
        span: Span,
        includes: SymbolFlags,
        excludes: SymbolFlags,
        out: &mut Vec<ByteSpan>,
    ) {
        if let Some(&prev) = self.bindings.get(&(scope_id, name))
            && prev.flags.intersects(excludes)
        {
            out.push(schemas::byte_span(prev.span));
        }
        self.record(scope_id, name, includes, span);
    }

    /// Check JS-module import/value collision on the top-level module scope.
    fn check_js_module_import_conflict(
        &self,
        scope: ScopeFrame,
        name: &'a str,
        out: &mut Vec<ByteSpan>,
    ) {
        if self.source_type.is_module()
            && !self.source_type.is_typescript()
            && scope.kind == ScopeKind::TopModule
            && let Some(&prev) = self.bindings.get(&(scope.id, name))
            && prev.flags.contains(SymbolFlags::Import)
        {
            out.push(schemas::byte_span(prev.span));
        }
    }

    /// Hoist one `var` binding through intermediate block scopes into `target` and check conflicts.
    fn hoist_var_ident(
        &mut self,
        target_idx: usize,
        target: ScopeFrame,
        ident: &'a BindingIdentifier<'a>,
        includes: SymbolFlags,
        out: &mut Vec<ByteSpan>,
    ) {
        let is_ts = self.source_type.is_typescript();
        let is_module = self.source_type.is_module();
        let excludes = SymbolFlags::FunctionScopedVariableExcludes;
        let name = ident.name.as_str();
        for idx in (target_idx + 1)..self.scopes.len() {
            let Some(block_id) = self.scopes.get(idx).map(|frame| frame.id) else {
                break;
            };
            if let Some(&prev) = self.bindings.get(&(block_id, name))
                && (prev.flags.intersects(excludes)
                    || (!is_ts && prev.flags.intersects(SymbolFlags::Function)))
            {
                out.push(schemas::byte_span(prev.span));
            }
            self.record(block_id, name, includes, ident.span);
        }
        self.check_js_module_import_conflict(target, name, out);
        if !is_ts
            && is_module
            && target.kind == ScopeKind::TopModule
            && let Some(&prev) = self.bindings.get(&(target.id, name))
            && prev.flags.intersects(SymbolFlags::Function)
        {
            out.push(schemas::byte_span(prev.span));
        }
        self.declare_on_scope(target.id, name, ident.span, includes, excludes, out);
    }

    /// Bind all declarators in a `VariableDeclaration` (`let`/`const`/`using`/`await using`/`var`).
    pub(super) fn bind_var_decl(
        &mut self,
        var_decl: &'a VariableDeclaration<'a>,
        out: &mut Vec<ByteSpan>,
    ) {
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
        if var_decl.kind.is_lexical() {
            let scope = self.current();
            for decl in &var_decl.declarations {
                walk_binding_pattern(&decl.id, |ident| {
                    let name = ident.name.as_str();
                    self.check_js_module_import_conflict(scope, name, out);
                    self.declare_on_scope(
                        scope.id,
                        name,
                        ident.span,
                        includes,
                        SymbolFlags::BlockScopedVariableExcludes,
                        out,
                    );
                });
            }
            return;
        }
        let target_idx = self.nearest_var_scope_idx();
        let Some(&target) = self.scopes.get(target_idx) else {
            return;
        };
        for decl in &var_decl.declarations {
            walk_binding_pattern(&decl.id, |ident| {
                self.hoist_var_ident(target_idx, target, ident, includes, out);
            });
        }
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
        name: &'a str,
        span: Span,
        includes: SymbolFlags,
    ) {
        self.record(scope.id, name, includes, span);
        if !func.r#async
            && !func.generator
            && scope.kind.is_var() == Flag::Lowered
            && scope.strict == ScriptStrictness::Sloppy
            && let Some(target_id) = self
                .scopes
                .get(self.nearest_var_scope_idx())
                .map(|frame| frame.id)
            && !self.bindings.contains_key(&(target_id, name))
        {
            self.record(target_id, name, includes, span);
        }
    }

    /// Bind a `FunctionDeclaration` that is the direct consequent or alternate of an `IfStatement`.
    pub(super) fn bind_if_branch_function_decl(
        &mut self,
        func: &'a Function<'a>,
        out: &mut Vec<ByteSpan>,
    ) {
        let Some(ident) = &func.id else {
            return;
        };
        let scope = self.current();
        if !self.source_type.is_typescript() && scope.strict == ScriptStrictness::Sloppy {
            let includes = Self::function_decl_flags(func);
            self.record_sloppy_block_function(
                func,
                scope,
                ident.name.as_str(),
                ident.span,
                includes,
            );
            return;
        }
        self.bind_function_decl(func, out);
    }

    /// Bind a `FunctionDeclaration`'s name in the current scope following Oxc JS/TS rules.
    pub(super) fn bind_function_decl(&mut self, func: &'a Function<'a>, out: &mut Vec<ByteSpan>) {
        let Some(ident) = &func.id else {
            return;
        };
        let scope = self.current();
        let is_ts = self.source_type.is_typescript();
        let is_module = self.source_type.is_module();
        let name = ident.name.as_str();
        let includes = Self::function_decl_flags(func);
        if is_ts {
            self.declare_on_scope(
                scope.id,
                name,
                ident.span,
                includes,
                SymbolFlags::FunctionExcludes,
                out,
            );
            return;
        }
        self.check_js_module_import_conflict(scope, name, out);
        let base_excludes = SymbolFlags::FunctionExcludes - SymbolFlags::FunctionScopedVariable;
        if let Some(&prev) = self.bindings.get(&(scope.id, name)) {
            if prev.flags.intersects(base_excludes) {
                out.push(schemas::byte_span(prev.span));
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
                    out.push(schemas::byte_span(prev.span));
                }
            }
        }
        self.record_sloppy_block_function(func, scope, name, ident.span, includes);
    }

    /// Bind a `ClassDeclaration`'s name in the current scope following Oxc JS/TS rules.
    pub(super) fn bind_class_decl(&mut self, class: &'a Class<'a>, out: &mut Vec<ByteSpan>) {
        let Some(ident) = &class.id else {
            return;
        };
        let scope = self.current();
        let name = ident.name.as_str();
        let includes = if class.declare {
            SymbolFlags::Class | SymbolFlags::Ambient
        } else {
            SymbolFlags::Class
        };
        self.check_js_module_import_conflict(scope, name, out);
        if !self.source_type.is_typescript()
            && let Some(&prev) = self.bindings.get(&(scope.id, name))
            && prev.flags.contains(SymbolFlags::Function)
        {
            out.push(schemas::byte_span(prev.span));
        }
        self.declare_on_scope(
            scope.id,
            name,
            ident.span,
            includes,
            SymbolFlags::ClassExcludes,
            out,
        );
    }

    /// Bind all specifiers of an ES `ImportDeclaration` in the current scope.
    pub(super) fn bind_import_decl(
        &mut self,
        decl: &'a ImportDeclaration<'a>,
        out: &mut Vec<ByteSpan>,
    ) {
        let Some(specs) = &decl.specifiers else {
            return;
        };
        let decl_is_type = decl.import_kind.is_type();
        for spec in specs {
            let (ident, is_type) = match spec {
                ImportDeclarationSpecifier::ImportSpecifier(item) => {
                    (&item.local, decl_is_type || item.import_kind.is_type())
                }
                ImportDeclarationSpecifier::ImportDefaultSpecifier(item) => {
                    (&item.local, decl_is_type)
                }
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(item) => {
                    (&item.local, decl_is_type)
                }
            };
            if is_type {
                self.bind_type_import_ident(ident, out);
            } else {
                self.bind_value_import_ident(ident, out);
            }
        }
    }

    /// Bind a TypeScript `import x = require(...)` / `import x = A.B` declaration.
    pub(super) fn bind_ts_import_equals(
        &mut self,
        decl: &'a TSImportEqualsDeclaration<'a>,
        out: &mut Vec<ByteSpan>,
    ) {
        self.bind_value_import_ident(&decl.id, out);
    }

    /// Bind one type-only ES import identifier.
    fn bind_type_import_ident(
        &mut self,
        ident: &'a BindingIdentifier<'a>,
        out: &mut Vec<ByteSpan>,
    ) {
        let scope = self.current();
        self.declare_on_scope(
            scope.id,
            ident.name.as_str(),
            ident.span,
            SymbolFlags::TypeImport,
            SymbolFlags::ImportBindingExcludes,
            out,
        );
    }

    /// Bind one value ES import identifier with Oxc's JS-module value-collision check.
    fn bind_value_import_ident(
        &mut self,
        ident: &'a BindingIdentifier<'a>,
        out: &mut Vec<ByteSpan>,
    ) {
        let scope = self.current();
        let name = ident.name.as_str();
        if self.source_type.is_module()
            && !self.source_type.is_typescript()
            && scope.kind == ScopeKind::TopModule
            && let Some(&prev) = self.bindings.get(&(scope.id, name))
            && prev
                .flags
                .intersects(SymbolFlags::Variable | SymbolFlags::Class | SymbolFlags::Function)
        {
            out.push(schemas::byte_span(prev.span));
        }
        self.declare_on_scope(
            scope.id,
            name,
            ident.span,
            SymbolFlags::Import,
            SymbolFlags::ImportBindingExcludes,
            out,
        );
    }

    /// Bind a TypeScript `type T = ...` declaration.
    pub(super) fn bind_ts_type_alias(
        &mut self,
        decl: &'a TSTypeAliasDeclaration<'a>,
        out: &mut Vec<ByteSpan>,
    ) {
        let scope = self.current();
        let includes = if decl.declare {
            SymbolFlags::TypeAlias | SymbolFlags::Ambient
        } else {
            SymbolFlags::TypeAlias
        };
        self.declare_on_scope(
            scope.id,
            decl.id.name.as_str(),
            decl.id.span,
            includes,
            SymbolFlags::TypeAliasExcludes,
            out,
        );
    }

    /// Bind a TypeScript `interface I { ... }` declaration (allows interface/class merging).
    pub(super) fn bind_ts_interface(
        &mut self,
        decl: &'a TSInterfaceDeclaration<'a>,
        out: &mut Vec<ByteSpan>,
    ) {
        let scope = self.current();
        let includes = if decl.declare {
            SymbolFlags::Interface | SymbolFlags::Ambient
        } else {
            SymbolFlags::Interface
        };
        self.declare_on_scope(
            scope.id,
            decl.id.name.as_str(),
            decl.id.span,
            includes,
            SymbolFlags::InterfaceExcludes,
            out,
        );
    }

    /// Bind a TypeScript `enum` / `const enum` declaration.
    pub(super) fn bind_ts_enum(
        &mut self,
        decl: &'a TSEnumDeclaration<'a>,
        out: &mut Vec<ByteSpan>,
    ) {
        let scope = self.current();
        let ambient = if decl.declare {
            SymbolFlags::Ambient
        } else {
            SymbolFlags::empty()
        };
        let (includes, excludes) = if decl.r#const {
            (
                SymbolFlags::ConstEnum | ambient,
                SymbolFlags::ConstEnumExcludes,
            )
        } else {
            (
                SymbolFlags::RegularEnum | ambient,
                SymbolFlags::RegularEnumExcludes,
            )
        };
        self.declare_on_scope(
            scope.id,
            decl.id.name.as_str(),
            decl.id.span,
            includes,
            excludes,
            out,
        );
    }

    /// Bind a TypeScript `namespace N { ... }` declaration if named by an identifier.
    pub(super) fn bind_ts_module(
        &mut self,
        decl: &'a TSModuleDeclaration<'a>,
        out: &mut Vec<ByteSpan>,
    ) {
        let TSModuleDeclarationName::Identifier(id) = &decl.id else {
            return;
        };
        let scope = self.current();
        let (mut includes, excludes) =
            if early_syntax_expr::is_module_instantiated(decl) == Flag::Raised {
                (SymbolFlags::ValueModule, SymbolFlags::ValueModuleExcludes)
            } else {
                (
                    SymbolFlags::NamespaceModule,
                    SymbolFlags::NamespaceModuleExcludes,
                )
            };
        if decl.declare {
            includes |= SymbolFlags::Ambient;
        }
        self.declare_on_scope(scope.id, id.name.as_str(), id.span, includes, excludes, out);
    }

    /// Bind formal parameters into the active `Function` scope and reject illegal duplicate names.
    pub(super) fn bind_formal_params(
        &mut self,
        params: &'a FormalParameters<'a>,
        strict: ScriptStrictness,
        out: &mut Vec<ByteSpan>,
    ) {
        let scope = self.current();
        let disallow_dups = matches!(
            params.kind,
            FormalParameterKind::ArrowFormalParameters
                | FormalParameterKind::UniqueFormalParameters
        ) || strict == ScriptStrictness::Strict
            || is_simple_parameter_list(params) == Flag::Lowered;
        let excludes = if disallow_dups {
            SymbolFlags::FunctionScopedVariable | SymbolFlags::FunctionScopedVariableExcludes
        } else {
            SymbolFlags::FunctionScopedVariableExcludes
        };
        for item in &params.items {
            walk_binding_pattern(&item.pattern, |ident| {
                self.declare_on_scope(
                    scope.id,
                    ident.name.as_str(),
                    ident.span,
                    SymbolFlags::FunctionScopedVariable,
                    excludes,
                    out,
                );
            });
        }
        if let Some(rest) = &params.rest {
            let rest_excludes =
                SymbolFlags::FunctionScopedVariable | SymbolFlags::FunctionScopedVariableExcludes;
            walk_binding_pattern(&rest.rest.argument, |ident| {
                self.declare_on_scope(
                    scope.id,
                    ident.name.as_str(),
                    ident.span,
                    SymbolFlags::FunctionScopedVariable,
                    rest_excludes,
                    out,
                );
            });
        }
    }

    /// Bind a `CatchParameter` into the active `Catch` scope following ECMAScript/Oxc rules.
    pub(super) fn bind_catch_param(
        &mut self,
        param: &'a CatchParameter<'a>,
        out: &mut Vec<ByteSpan>,
    ) {
        let scope = self.current();
        if let BindingPattern::BindingIdentifier(ident) = &param.pattern {
            self.record(
                scope.id,
                ident.name.as_str(),
                SymbolFlags::FunctionScopedVariable | SymbolFlags::CatchVariable,
                ident.span,
            );
            return;
        }
        walk_binding_pattern(&param.pattern, |ident| {
            self.declare_on_scope(
                scope.id,
                ident.name.as_str(),
                ident.span,
                SymbolFlags::BlockScopedVariable | SymbolFlags::CatchVariable,
                SymbolFlags::BlockScopedVariableExcludes,
                out,
            );
        });
    }
}
