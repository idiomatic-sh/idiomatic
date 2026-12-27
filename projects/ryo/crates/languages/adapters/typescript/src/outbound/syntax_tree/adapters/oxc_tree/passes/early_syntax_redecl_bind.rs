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

/// Bind one type-only ES import identifier.
fn bind_type_import_ident<'a>(
    tracker: &mut RedeclTracker<'a>,
    ident: &'a BindingIdentifier<'a>,
    out: &mut Vec<ByteSpan>,
) -> Result<(), WalkError> {
    let scope = tracker.current()?;
    tracker.declare_on_scope(
        scope,
        ident.name.as_str(),
        ident.span,
        SymbolFlags::TypeImport,
        SymbolFlags::ImportBindingExcludes,
        out,
    )
}

/// Bind one value ES import identifier with Oxc's JS-module value-collision check.
fn bind_value_import_ident<'a>(
    tracker: &mut RedeclTracker<'a>,
    ident: &'a BindingIdentifier<'a>,
    out: &mut Vec<ByteSpan>,
) -> Result<(), WalkError> {
    let scope = tracker.current()?;
    let name = ident.name.as_str();
    if tracker.source_type().is_module()
        && !tracker.source_type().is_typescript()
        && scope.kind == ScopeKind::TopModule
        && let BindingLookup::Found(prev) = tracker.binding_in(scope, name)
        && prev
            .flags
            .intersects(SymbolFlags::Variable | SymbolFlags::Class | SymbolFlags::Function)
    {
        out.push(schemas::byte_span(prev.span));
    }
    tracker.declare_on_scope(
        scope,
        name,
        ident.span,
        SymbolFlags::Import,
        SymbolFlags::ImportBindingExcludes,
        out,
    )
}

/// Bind all specifiers of an ES `ImportDeclaration` in the current scope.
pub(super) fn bind_import_decl<'a>(
    tracker: &mut RedeclTracker<'a>,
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
            ImportDeclarationSpecifier::ImportDefaultSpecifier(item) => (&item.local, decl_is_type),
            ImportDeclarationSpecifier::ImportNamespaceSpecifier(item) => {
                (&item.local, decl_is_type)
            }
        };
        if is_type {
            bind_type_import_ident(tracker, ident, out)?;
        } else {
            bind_value_import_ident(tracker, ident, out)?;
        }
    }
    Ok(())
}

/// Bind a TypeScript `import x = require(...)` / `import x = A.B` declaration.
pub(super) fn bind_ts_import_equals<'a>(
    tracker: &mut RedeclTracker<'a>,
    decl: &'a TSImportEqualsDeclaration<'a>,
    out: &mut Vec<ByteSpan>,
) -> Result<(), WalkError> {
    bind_value_import_ident(tracker, &decl.id, out)
}

/// Bind a TypeScript `type T = ...` declaration.
pub(super) fn bind_ts_type_alias<'a>(
    tracker: &mut RedeclTracker<'a>,
    decl: &'a TSTypeAliasDeclaration<'a>,
    out: &mut Vec<ByteSpan>,
) -> Result<(), WalkError> {
    let scope = tracker.current()?;
    let includes = if decl.declare {
        SymbolFlags::TypeAlias | SymbolFlags::Ambient
    } else {
        SymbolFlags::TypeAlias
    };
    tracker.declare_on_scope(
        scope,
        decl.id.name.as_str(),
        decl.id.span,
        includes,
        SymbolFlags::TypeAliasExcludes,
        out,
    )
}

/// Bind a TypeScript `interface I { ... }` declaration (allows interface/class merging).
pub(super) fn bind_ts_interface<'a>(
    tracker: &mut RedeclTracker<'a>,
    decl: &'a TSInterfaceDeclaration<'a>,
    out: &mut Vec<ByteSpan>,
) -> Result<(), WalkError> {
    let scope = tracker.current()?;
    let includes = if decl.declare {
        SymbolFlags::Interface | SymbolFlags::Ambient
    } else {
        SymbolFlags::Interface
    };
    tracker.declare_on_scope(
        scope,
        decl.id.name.as_str(),
        decl.id.span,
        includes,
        SymbolFlags::InterfaceExcludes,
        out,
    )
}

/// Bind a TypeScript `enum` / `const enum` declaration.
pub(super) fn bind_ts_enum<'a>(
    tracker: &mut RedeclTracker<'a>,
    decl: &'a TSEnumDeclaration<'a>,
    out: &mut Vec<ByteSpan>,
) -> Result<(), WalkError> {
    let scope = tracker.current()?;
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
    tracker.declare_on_scope(
        scope,
        decl.id.name.as_str(),
        decl.id.span,
        includes,
        excludes,
        out,
    )
}

/// Runtime value-instantiation classification of a TypeScript `namespace` / `module`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ModuleInstantiation {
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

impl ModuleInstCache {
    /// Construct an empty cache with zero heap allocations until a namespace is encountered.
    pub(super) fn empty() -> Self {
        Self {
            entries: FxHashMap::with_hasher(FxBuildHasher),
        }
    }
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

/// Whether `stmt` inside a `TSModuleBlock` contributes no runtime instantiation.
fn is_stmt_non_instantiated<'a>(
    stmt: &'a Statement<'a>,
    nested: &mut Vec<&'a TSModuleDeclaration<'a>>,
) -> Flag {
    match stmt {
        Statement::TSTypeAliasDeclaration(_)
        | Statement::TSInterfaceDeclaration(_)
        | Statement::ImportDeclaration(_)
        | Statement::EmptyStatement(_) => Flag::Raised,
        Statement::TSEnumDeclaration(en) => {
            if en.r#const {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        Statement::TSModuleDeclaration(inner) => {
            nested.push(inner);
            Flag::Raised
        }
        Statement::ExportNamedDeclaration(exp) => {
            if exp.export_kind.is_type() {
                return Flag::Raised;
            }
            let Some(decl) = &exp.declaration else {
                return Flag::Raised;
            };
            match decl {
                Declaration::TSTypeAliasDeclaration(_) | Declaration::TSInterfaceDeclaration(_) => {
                    Flag::Raised
                }
                Declaration::TSEnumDeclaration(en) => {
                    if en.r#const {
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    }
                }
                Declaration::TSModuleDeclaration(inner) => {
                    nested.push(inner);
                    Flag::Raised
                }
                Declaration::VariableDeclaration(_)
                | Declaration::FunctionDeclaration(_)
                | Declaration::ClassDeclaration(_)
                | Declaration::TSGlobalDeclaration(_)
                | Declaration::TSImportEqualsDeclaration(_) => Flag::Lowered,
            }
        }
        Statement::ExportAllDeclaration(exp) => {
            if exp.export_kind.is_type() {
                Flag::Raised
            } else {
                Flag::Lowered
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
        | Statement::TSNamespaceExportDeclaration(_) => Flag::Lowered,
    }
}

/// Scan one `TSModuleBlock`'s direct statements for runtime instantiation, queueing nested namespaces.
fn scan_module_block<'a>(
    stmts: &'a [Statement<'a>],
    nested: &mut Vec<&'a TSModuleDeclaration<'a>>,
) -> Flag {
    for stmt in stmts {
        if is_stmt_non_instantiated(stmt, nested) == Flag::Lowered {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Return the stable arena address of a `TSModuleDeclaration`.
#[inline]
fn module_addr<'a>(decl: &'a TSModuleDeclaration<'a>) -> Address {
    AstKind::TSModuleDeclaration(decl).address()
}

/// Resolve one `TSModuleDeclaration` immediately from `cache`/direct body or defer onto `frames`.
fn try_resolve_module<'a>(
    decl: &'a TSModuleDeclaration<'a>,
    frames: &mut Vec<ModuleInstFrame>,
    pending: &mut Vec<&'a TSModuleDeclaration<'a>>,
    cache: &mut ModuleInstCache,
) -> ModuleResolution {
    let addr = module_addr(decl);
    if let Some(&cached) = cache.entries.get(&addr) {
        return ModuleResolution::Resolved(cached);
    }
    let Some(body) = &decl.body else {
        cache
            .entries
            .extend([(addr, ModuleInstantiation::Instantiated)]);
        return ModuleResolution::Resolved(ModuleInstantiation::Instantiated);
    };
    match body {
        TSModuleDeclarationBody::TSModuleDeclaration(inner) => {
            if let Some(&cached) = cache.entries.get(&module_addr(inner)) {
                cache.entries.extend([(addr, cached)]);
                return ModuleResolution::Resolved(cached);
            }
            let pending_start = pending.len();
            pending.push(inner);
            frames.push(ModuleInstFrame {
                addr,
                pending_start,
            });
            ModuleResolution::Deferred
        }
        TSModuleDeclarationBody::TSModuleBlock(block) => {
            let pending_start = pending.len();
            if scan_module_block(&block.body, pending) == Flag::Raised {
                pending.truncate(pending_start);
                cache
                    .entries
                    .extend([(addr, ModuleInstantiation::Instantiated)]);
                return ModuleResolution::Resolved(ModuleInstantiation::Instantiated);
            }
            if pending.len() == pending_start {
                cache
                    .entries
                    .extend([(addr, ModuleInstantiation::TypeOnly)]);
                return ModuleResolution::Resolved(ModuleInstantiation::TypeOnly);
            }
            frames.push(ModuleInstFrame {
                addr,
                pending_start,
            });
            ModuleResolution::Deferred
        }
    }
}

/// Mark every active ancestor namespace frame as instantiated when any descendant is instantiated.
fn mark_ancestors_instantiated(frames: &mut Vec<ModuleInstFrame>, cache: &mut ModuleInstCache) {
    for frame in frames.drain(..) {
        cache
            .entries
            .extend([(frame.addr, ModuleInstantiation::Instantiated)]);
    }
}

/// Iteratively determine and memoize whether a `TSModuleDeclaration` is value-instantiated in O(N) total time.
fn classify_module_instantiation<'a>(
    decl: &'a TSModuleDeclaration<'a>,
    cache: &mut ModuleInstCache,
) -> ModuleInstantiation {
    let root_addr = module_addr(decl);
    if let Some(&cached) = cache.entries.get(&root_addr) {
        return cached;
    }
    let mut frames = Vec::new();
    let mut pending = Vec::new();
    match try_resolve_module(decl, &mut frames, &mut pending, cache) {
        ModuleResolution::Resolved(status) => return status,
        ModuleResolution::Deferred => {}
    }
    while let Some(&top) = frames.last() {
        if pending.len() == top.pending_start {
            frames.truncate(frames.len().saturating_sub(1));
            cache
                .entries
                .extend([(top.addr, ModuleInstantiation::TypeOnly)]);
            continue;
        }
        let Some(child) = pending.pop() else {
            break;
        };
        match try_resolve_module(child, &mut frames, &mut pending, cache) {
            ModuleResolution::Deferred
            | ModuleResolution::Resolved(ModuleInstantiation::TypeOnly) => {}
            ModuleResolution::Resolved(ModuleInstantiation::Instantiated) => {
                mark_ancestors_instantiated(&mut frames, cache);
                return ModuleInstantiation::Instantiated;
            }
        }
    }
    ModuleInstantiation::TypeOnly
}

/// Bind a TypeScript `namespace N { ... }` declaration if named by an identifier.
pub(super) fn bind_ts_module<'a>(
    tracker: &mut RedeclTracker<'a>,
    decl: &'a TSModuleDeclaration<'a>,
    cache: &mut ModuleInstCache,
    out: &mut Vec<ByteSpan>,
) -> Result<(), WalkError> {
    let TSModuleDeclarationName::Identifier(id) = &decl.id else {
        return Ok(());
    };
    let scope = tracker.current()?;
    let (mut includes, excludes) = match classify_module_instantiation(decl, cache) {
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
    tracker.declare_on_scope(scope, id.name.as_str(), id.span, includes, excludes, out)
}

/// Bind formal parameters into the active `Function` scope and reject illegal duplicate names.
pub(super) fn bind_formal_params<'a>(
    tracker: &mut RedeclTracker<'a>,
    params: &'a FormalParameters<'a>,
    strict: ScriptStrictness,
    out: &mut Vec<ByteSpan>,
) -> Result<(), WalkError> {
    let scope = tracker.current()?;
    let disallow_dups = matches!(
        params.kind,
        FormalParameterKind::ArrowFormalParameters | FormalParameterKind::UniqueFormalParameters
    ) || strict == ScriptStrictness::Strict
        || is_simple_parameter_list(params) == Flag::Lowered;
    let excludes = if disallow_dups {
        SymbolFlags::FunctionScopedVariable | SymbolFlags::FunctionScopedVariableExcludes
    } else {
        SymbolFlags::FunctionScopedVariableExcludes
    };
    for item in &params.items {
        walk_binding_pattern(&item.pattern, |ident| {
            tracker.declare_on_scope(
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
            tracker.declare_on_scope(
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
pub(super) fn bind_catch_param<'a>(
    tracker: &mut RedeclTracker<'a>,
    param: &'a CatchParameter<'a>,
    out: &mut Vec<ByteSpan>,
) -> Result<(), WalkError> {
    let scope = tracker.current()?;
    if let BindingPattern::BindingIdentifier(ident) = &param.pattern {
        tracker.record(
            scope,
            ident.name.as_str(),
            SymbolFlags::FunctionScopedVariable | SymbolFlags::CatchVariable,
            ident.span,
        );
        return Ok(());
    }
    walk_binding_pattern(&param.pattern, |ident| {
        tracker.declare_on_scope(
            scope,
            ident.name.as_str(),
            ident.span,
            SymbolFlags::BlockScopedVariable | SymbolFlags::CatchVariable,
            SymbolFlags::BlockScopedVariableExcludes,
            out,
        )
    })
}
