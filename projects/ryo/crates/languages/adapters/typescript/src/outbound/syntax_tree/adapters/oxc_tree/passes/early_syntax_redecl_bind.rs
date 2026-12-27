//! Import, TypeScript declaration, formal-parameter, and catch-parameter bindings for `RedeclTracker`.

use super::super::schemas;
use super::early_syntax_redecl::{BindingLookup, RedeclTracker, ScopeKind, ScriptStrictness};
use oxc_allocator::{Address, GetAddress as _};
use oxc_ast::AstKind;
use oxc_ast::ast::{
    BindingIdentifier, BindingPattern, CatchParameter, Declaration, FormalParameterKind,
    FormalParameters, ImportDeclaration, ImportDeclarationSpecifier, Statement, TSEnumDeclaration,
    TSImportEqualsDeclaration, TSInterfaceDeclaration, TSModuleDeclaration,
    TSModuleDeclarationBody, TSModuleDeclarationName, TSTypeAliasDeclaration,
};
use oxc_span::Span;
use oxc_syntax::symbol::SymbolFlags;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::connection::errors::WalkError;
use ryo_language::{ByteSpan, Flag};

/// Iteratively invoke `on_ident` on every `BindingIdentifier` inside `pat`.
pub(super) fn walk_binding_pattern<'a>(
    pat: &'a BindingPattern<'a>,
    mut on_ident: impl FnMut(&'a BindingIdentifier<'a>) -> Result<(), WalkError>,
) -> Result<(), WalkError> {
    let mut stack = vec![pat];
    while let Some(cur) = stack.pop() {
        match cur {
            BindingPattern::BindingIdentifier(ident) => on_ident(ident)?,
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
    Ok(())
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
) -> Result<(), WalkError> {
    if params.kind != FormalParameterKind::Signature || params.items.len() < 2 {
        return Ok(());
    }
    let mut seen: FxHashMap<&'a str, Span> = FxHashMap::with_hasher(FxBuildHasher);
    for item in &params.items {
        walk_binding_pattern(&item.pattern, |ident| {
            if let Some(prev) = seen.insert(ident.name.as_str(), ident.span) {
                out.push(schemas::byte_span(prev));
            }
            Ok(())
        })?;
    }
    if let Some(rest) = &params.rest {
        walk_binding_pattern(&rest.rest.argument, |ident| {
            if let Some(prev) = seen.insert(ident.name.as_str(), ident.span) {
                out.push(schemas::byte_span(prev));
            }
            Ok(())
        })?;
    }
    Ok(())
}

/// Scoped binder wrapper around `RedeclTracker` avoiding split inherent `impl` blocks.
pub(super) struct RedeclBinder<'r, 'a>(pub(super) &'r mut RedeclTracker<'a>);

impl<'a> RedeclBinder<'_, 'a> {
    /// Bind one type-only ES import identifier.
    fn bind_type_import_ident(
        &mut self,
        ident: &'a BindingIdentifier<'a>,
        out: &mut Vec<ByteSpan>,
    ) -> Result<(), WalkError> {
        let scope = self.0.current()?;
        self.0.declare_on_scope(
            scope,
            ident.name.as_str(),
            ident.span,
            SymbolFlags::TypeImport,
            SymbolFlags::ImportBindingExcludes,
            out,
        )
    }

    /// Bind one value ES import identifier with Oxc's JS-module value-collision check.
    fn bind_value_import_ident(
        &mut self,
        ident: &'a BindingIdentifier<'a>,
        out: &mut Vec<ByteSpan>,
    ) -> Result<(), WalkError> {
        let scope = self.0.current()?;
        let name = ident.name.as_str();
        if self.0.source_type().is_module()
            && !self.0.source_type().is_typescript()
            && scope.kind == ScopeKind::TopModule
            && let BindingLookup::Found(prev) = self.0.binding_in(scope, name)
            && prev
                .flags
                .intersects(SymbolFlags::Variable | SymbolFlags::Class | SymbolFlags::Function)
        {
            out.push(schemas::byte_span(prev.span));
        }
        self.0.declare_on_scope(
            scope,
            name,
            ident.span,
            SymbolFlags::Import,
            SymbolFlags::ImportBindingExcludes,
            out,
        )
    }

    /// Bind all specifiers of an ES `ImportDeclaration` in the current scope.
    pub(super) fn bind_import_decl(
        &mut self,
        decl: &'a ImportDeclaration<'a>,
        out: &mut Vec<ByteSpan>,
    ) -> Result<(), WalkError> {
        let Some(specs) = &decl.specifiers else {
            return Ok(());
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
                self.bind_type_import_ident(ident, out)?;
            } else {
                self.bind_value_import_ident(ident, out)?;
            }
        }
        Ok(())
    }

    /// Bind a TypeScript `import x = require(...)` / `import x = A.B` declaration.
    pub(super) fn bind_ts_import_equals(
        &mut self,
        decl: &'a TSImportEqualsDeclaration<'a>,
        out: &mut Vec<ByteSpan>,
    ) -> Result<(), WalkError> {
        self.bind_value_import_ident(&decl.id, out)
    }

    /// Bind a TypeScript `type T = ...` declaration.
    pub(super) fn bind_ts_type_alias(
        &mut self,
        decl: &'a TSTypeAliasDeclaration<'a>,
        out: &mut Vec<ByteSpan>,
    ) -> Result<(), WalkError> {
        let scope = self.0.current()?;
        let includes = if decl.declare {
            SymbolFlags::TypeAlias | SymbolFlags::Ambient
        } else {
            SymbolFlags::TypeAlias
        };
        self.0.declare_on_scope(
            scope,
            decl.id.name.as_str(),
            decl.id.span,
            includes,
            SymbolFlags::TypeAliasExcludes,
            out,
        )
    }

    /// Bind a TypeScript `interface I { ... }` declaration (allows interface/class merging).
    pub(super) fn bind_ts_interface(
        &mut self,
        decl: &'a TSInterfaceDeclaration<'a>,
        out: &mut Vec<ByteSpan>,
    ) -> Result<(), WalkError> {
        let scope = self.0.current()?;
        let includes = if decl.declare {
            SymbolFlags::Interface | SymbolFlags::Ambient
        } else {
            SymbolFlags::Interface
        };
        self.0.declare_on_scope(
            scope,
            decl.id.name.as_str(),
            decl.id.span,
            includes,
            SymbolFlags::InterfaceExcludes,
            out,
        )
    }

    /// Bind a TypeScript `enum` / `const enum` declaration.
    pub(super) fn bind_ts_enum(
        &mut self,
        decl: &'a TSEnumDeclaration<'a>,
        out: &mut Vec<ByteSpan>,
    ) -> Result<(), WalkError> {
        let scope = self.0.current()?;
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
        self.0.declare_on_scope(
            scope,
            decl.id.name.as_str(),
            decl.id.span,
            includes,
            excludes,
            out,
        )
    }

    /// Bind a TypeScript `namespace N { ... }` declaration if named by an identifier.
    pub(super) fn bind_ts_module(
        &mut self,
        decl: &'a TSModuleDeclaration<'a>,
        out: &mut Vec<ByteSpan>,
    ) -> Result<(), WalkError> {
        let TSModuleDeclarationName::Identifier(id) = &decl.id else {
            return Ok(());
        };
        let scope = self.0.current()?;
        let (mut includes, excludes) = match self
            .0
            .module_instantiated
            .classify_module_instantiation(decl)?
        {
            ModuleInstantiation::Instantiated => {
                (SymbolFlags::ValueModule, SymbolFlags::ValueModuleExcludes)
            }
            ModuleInstantiation::TypeOnly => (
                SymbolFlags::NamespaceModule,
                SymbolFlags::NamespaceModuleExcludes,
            ),
        };
        if decl.declare {
            includes |= SymbolFlags::Ambient;
        }
        self.0
            .declare_on_scope(scope, id.name.as_str(), id.span, includes, excludes, out)
    }

    /// Bind formal parameters into the active `Function` scope and reject illegal duplicate names.
    pub(super) fn bind_formal_params(
        &mut self,
        params: &'a FormalParameters<'a>,
        strict: ScriptStrictness,
        out: &mut Vec<ByteSpan>,
    ) -> Result<(), WalkError> {
        let scope = self.0.current()?;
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
                self.0.declare_on_scope(
                    scope,
                    ident.name.as_str(),
                    ident.span,
                    SymbolFlags::FunctionScopedVariable,
                    excludes,
                    out,
                )
            })?;
        }
        if let Some(rest) = &params.rest {
            let rest_excludes =
                SymbolFlags::FunctionScopedVariable | SymbolFlags::FunctionScopedVariableExcludes;
            walk_binding_pattern(&rest.rest.argument, |ident| {
                self.0.declare_on_scope(
                    scope,
                    ident.name.as_str(),
                    ident.span,
                    SymbolFlags::FunctionScopedVariable,
                    rest_excludes,
                    out,
                )
            })?;
        }
        Ok(())
    }

    /// Bind a `CatchParameter` into the active `Catch` scope following ECMAScript/Oxc rules.
    pub(super) fn bind_catch_param(
        &mut self,
        param: &'a CatchParameter<'a>,
        out: &mut Vec<ByteSpan>,
    ) -> Result<(), WalkError> {
        let scope = self.0.current()?;
        if let BindingPattern::BindingIdentifier(ident) = &param.pattern {
            self.0.record(
                scope,
                ident.name.as_str(),
                SymbolFlags::FunctionScopedVariable | SymbolFlags::CatchVariable,
                ident.span,
            );
            return Ok(());
        }
        walk_binding_pattern(&param.pattern, |ident| {
            self.0.declare_on_scope(
                scope,
                ident.name.as_str(),
                ident.span,
                SymbolFlags::BlockScopedVariable | SymbolFlags::CatchVariable,
                SymbolFlags::BlockScopedVariableExcludes,
                out,
            )
        })
    }
}

/// Runtime value-instantiation classification of a TypeScript `namespace` / `module`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ModuleInstantiation {
    /// Contains only type-level or non-instantiated declarations.
    TypeOnly,
    /// Contains at least one runtime-instantiated declaration or statement.
    Instantiated,
}

/// Memoized `TSModuleDeclaration` value-instantiation table keyed by arena address (O(N) total).
pub(super) struct ModuleInstCache {
    /// Cached instantiation verdict per visited `TSModuleDeclaration` arena address.
    entries: FxHashMap<Address, ModuleInstantiation>,
}

/// Outcome of trying to resolve one `TSModuleDeclaration`'s instantiation immediately.
enum ModuleResolution {
    /// Instantiation status is already known and stored in the memo table.
    Resolved(ModuleInstantiation),
    /// Deferred until pushed nested `TSModuleDeclaration` children finish.
    Deferred,
}

/// Active frame in iterative post-order `TSModuleDeclaration` instantiation evaluation.
#[derive(Clone, Copy)]
struct ModuleInstFrame {
    /// Arena address of the `TSModuleDeclaration` being evaluated.
    addr: Address,
    /// Start index in `pending` for this frame's remaining nested namespace children.
    pending_start: usize,
}

/// Iterative post-order solver for `TSModuleDeclaration` value-instantiation classification.
struct ModuleInstSolver<'a, 'c> {
    /// Active ancestor namespace frames awaiting nested namespace verdicts.
    frames: Vec<ModuleInstFrame>,
    /// Pending nested namespace children queued for evaluation.
    pending: Vec<&'a TSModuleDeclaration<'a>>,
    /// Memoized verdict cache keyed by arena address.
    cache: &'c mut ModuleInstCache,
}

/// Classification of one statement inside a `TSModuleBlock`.
enum StmtInstClass<'a> {
    /// Statement is non-instantiated and introduces no nested namespace.
    NonInstantiated,
    /// Statement is a nested namespace whose instantiation must be evaluated.
    NestedNamespace(&'a TSModuleDeclaration<'a>),
    /// Statement produces runtime instantiation.
    Instantiated,
}

/// Classify whether one statement inside a `TSModuleBlock` contributes runtime instantiation.
fn classify_module_stmt<'a>(stmt: &'a Statement<'a>) -> StmtInstClass<'a> {
    match stmt {
        Statement::TSTypeAliasDeclaration(_)
        | Statement::TSInterfaceDeclaration(_)
        | Statement::ImportDeclaration(_)
        | Statement::EmptyStatement(_) => StmtInstClass::NonInstantiated,
        Statement::TSEnumDeclaration(en) => {
            if en.r#const {
                StmtInstClass::NonInstantiated
            } else {
                StmtInstClass::Instantiated
            }
        }
        Statement::TSModuleDeclaration(inner) => StmtInstClass::NestedNamespace(inner),
        Statement::ExportNamedDeclaration(exp) => {
            if exp.export_kind.is_type() {
                return StmtInstClass::NonInstantiated;
            }
            let Some(decl) = &exp.declaration else {
                return StmtInstClass::NonInstantiated;
            };
            match decl {
                Declaration::TSTypeAliasDeclaration(_) | Declaration::TSInterfaceDeclaration(_) => {
                    StmtInstClass::NonInstantiated
                }
                Declaration::TSEnumDeclaration(en) => {
                    if en.r#const {
                        StmtInstClass::NonInstantiated
                    } else {
                        StmtInstClass::Instantiated
                    }
                }
                Declaration::TSModuleDeclaration(inner) => StmtInstClass::NestedNamespace(inner),
                Declaration::VariableDeclaration(_)
                | Declaration::FunctionDeclaration(_)
                | Declaration::ClassDeclaration(_)
                | Declaration::TSGlobalDeclaration(_)
                | Declaration::TSImportEqualsDeclaration(_) => StmtInstClass::Instantiated,
            }
        }
        Statement::ExportAllDeclaration(exp) => {
            if exp.export_kind.is_type() {
                StmtInstClass::NonInstantiated
            } else {
                StmtInstClass::Instantiated
            }
        }
        Statement::BlockStatement(_)
        | Statement::BreakStatement(_)
        | Statement::ContinueStatement(_)
        | Statement::DebuggerStatement(_)
        | Statement::DoWhileStatement(_)
        | Statement::ExpressionStatement(_)
        | Statement::ForInStatement(_)
        | Statement::ForOfStatement(_)
        | Statement::ForStatement(_)
        | Statement::IfStatement(_)
        | Statement::LabeledStatement(_)
        | Statement::ReturnStatement(_)
        | Statement::SwitchStatement(_)
        | Statement::ThrowStatement(_)
        | Statement::TryStatement(_)
        | Statement::WhileStatement(_)
        | Statement::WithStatement(_)
        | Statement::VariableDeclaration(_)
        | Statement::FunctionDeclaration(_)
        | Statement::ClassDeclaration(_)
        | Statement::TSGlobalDeclaration(_)
        | Statement::TSImportEqualsDeclaration(_)
        | Statement::ExportDefaultDeclaration(_)
        | Statement::TSExportAssignment(_)
        | Statement::TSNamespaceExportDeclaration(_) => StmtInstClass::Instantiated,
    }
}

impl<'a> ModuleInstSolver<'a, '_> {
    /// Resolve one `TSModuleDeclaration` immediately from `cache`/direct body or defer onto `frames`.
    fn try_resolve_module(&mut self, decl: &'a TSModuleDeclaration<'a>) -> ModuleResolution {
        let addr = AstKind::TSModuleDeclaration(decl).address();
        if let Some(&cached) = self.cache.entries.get(&addr) {
            return ModuleResolution::Resolved(cached);
        }
        let Some(body) = &decl.body else {
            self.cache
                .entries
                .extend([(addr, ModuleInstantiation::Instantiated)]);
            return ModuleResolution::Resolved(ModuleInstantiation::Instantiated);
        };
        match body {
            TSModuleDeclarationBody::TSModuleDeclaration(inner) => {
                let inner_addr = AstKind::TSModuleDeclaration(inner).address();
                if let Some(&cached) = self.cache.entries.get(&inner_addr) {
                    self.cache.entries.extend([(addr, cached)]);
                    return ModuleResolution::Resolved(cached);
                }
                let pending_start = self.pending.len();
                self.pending.push(inner);
                self.frames.push(ModuleInstFrame {
                    addr,
                    pending_start,
                });
                ModuleResolution::Deferred
            }
            TSModuleDeclarationBody::TSModuleBlock(block) => {
                let pending_start = self.pending.len();
                for stmt in &block.body {
                    match classify_module_stmt(stmt) {
                        StmtInstClass::NonInstantiated => {}
                        StmtInstClass::NestedNamespace(inner) => self.pending.push(inner),
                        StmtInstClass::Instantiated => {
                            self.pending.truncate(pending_start);
                            if self.pending.capacity() > 64 {
                                self.pending.shrink_to(64);
                            }
                            self.cache
                                .entries
                                .extend([(addr, ModuleInstantiation::Instantiated)]);
                            return ModuleResolution::Resolved(ModuleInstantiation::Instantiated);
                        }
                    }
                }
                if self.pending.len() == pending_start {
                    self.cache
                        .entries
                        .extend([(addr, ModuleInstantiation::TypeOnly)]);
                    return ModuleResolution::Resolved(ModuleInstantiation::TypeOnly);
                }
                self.frames.push(ModuleInstFrame {
                    addr,
                    pending_start,
                });
                ModuleResolution::Deferred
            }
        }
    }
}

impl ModuleInstCache {
    /// Construct an empty cache with zero heap allocations until a namespace is encountered.
    pub(super) fn empty() -> Self {
        Self {
            entries: FxHashMap::with_hasher(FxBuildHasher),
        }
    }

    /// Iteratively determine and memoize whether a `TSModuleDeclaration` is value-instantiated in O(N) total time.
    pub(super) fn classify_module_instantiation<'a>(
        &mut self,
        decl: &'a TSModuleDeclaration<'a>,
    ) -> Result<ModuleInstantiation, WalkError> {
        let root_addr = AstKind::TSModuleDeclaration(decl).address();
        if let Some(&cached) = self.entries.get(&root_addr) {
            return Ok(cached);
        }
        let mut solver = ModuleInstSolver {
            frames: Vec::with_capacity(8),
            pending: Vec::with_capacity(8),
            cache: self,
        };
        match solver.try_resolve_module(decl) {
            ModuleResolution::Resolved(status) => return Ok(status),
            ModuleResolution::Deferred => {}
        }
        while let Some(&top) = solver.frames.last() {
            if solver.pending.len() < top.pending_start {
                return Err(WalkError::Library);
            }
            if solver.pending.len() == top.pending_start {
                solver
                    .frames
                    .truncate(solver.frames.len().saturating_sub(1));
                solver
                    .cache
                    .entries
                    .extend([(top.addr, ModuleInstantiation::TypeOnly)]);
                continue;
            }
            let Some(child) = solver.pending.pop() else {
                return Err(WalkError::Library);
            };
            match solver.try_resolve_module(child) {
                ModuleResolution::Deferred
                | ModuleResolution::Resolved(ModuleInstantiation::TypeOnly) => {}
                ModuleResolution::Resolved(ModuleInstantiation::Instantiated) => {
                    solver.cache.entries.extend(
                        solver
                            .frames
                            .drain(..)
                            .map(|frame| (frame.addr, ModuleInstantiation::Instantiated)),
                    );
                    return Ok(ModuleInstantiation::Instantiated);
                }
            }
        }
        Ok(ModuleInstantiation::TypeOnly)
    }
}
