//! Import, TypeScript declaration, formal-parameter, and catch-parameter bindings for `RedeclTracker`.

use super::super::schemas;
use super::early_syntax_expr;
use super::early_syntax_redecl::{RedeclTracker, ScopeKind, ScriptStrictness};
use oxc_ast::ast::{
    BindingIdentifier, BindingPattern, CatchParameter, FormalParameterKind, FormalParameters,
    ImportDeclaration, ImportDeclarationSpecifier, TSEnumDeclaration, TSImportEqualsDeclaration,
    TSInterfaceDeclaration, TSModuleDeclaration, TSModuleDeclarationName, TSTypeAliasDeclaration,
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
        && let Some(prev) = tracker.binding_in(scope, name)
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

/// Bind a TypeScript `namespace N { ... }` declaration if named by an identifier.
pub(super) fn bind_ts_module<'a>(
    tracker: &mut RedeclTracker<'a>,
    decl: &'a TSModuleDeclaration<'a>,
    out: &mut Vec<ByteSpan>,
) -> Result<(), WalkError> {
    let TSModuleDeclarationName::Identifier(id) = &decl.id else {
        return Ok(());
    };
    let scope = tracker.current()?;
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
