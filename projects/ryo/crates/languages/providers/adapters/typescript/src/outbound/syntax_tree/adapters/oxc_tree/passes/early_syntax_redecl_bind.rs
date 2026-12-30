//! Import, TypeScript declaration, formal-parameter, and catch-parameter bindings for `RedeclTracker`.

use super::super::schemas;
use super::early_syntax_mod_inst::{BindingPatIter, ModuleInstantiation};
use super::early_syntax_redecl::{
    BindingLookup, IdentName, RedeclTracker, ScopeFrame, ScopeKind, ScriptStrictness,
};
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

/// Accumulator tracking duplicate parameter names inside one TypeScript overload signature.
struct SigParamChecker<'a, 'out> {
    /// Previously seen parameter names mapped to their first span.
    seen: FxHashMap<IdentName<'a>, Span>,
    /// Output diagnostic byte spans.
    out: &'out mut Vec<ByteSpan>,
}

impl<'a> SigParamChecker<'a, '_> {
    /// Record every `BindingIdentifier` in `pat`, emitting a diagnostic on duplicates.
    fn record_pattern(&mut self, pat: &'a BindingPattern<'a>) {
        for ident in BindingPatIter::new(pat) {
            if let Some(prev) = self.seen.insert(IdentName(ident.name.as_str()), ident.span) {
                self.out.push(schemas::byte_span(prev));
            }
        }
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
    let mut checker = SigParamChecker {
        seen: FxHashMap::with_hasher(FxBuildHasher),
        out,
    };
    for item in &params.items {
        checker.record_pattern(&item.pattern);
    }
    if let Some(rest) = &params.rest {
        checker.record_pattern(&rest.rest.argument);
    }
    Ok(())
}

/// Bind one type-only ES import identifier.
pub(super) fn bind_type_import_ident<'a>(
    tracker: &mut RedeclTracker<'a, '_>,
    ident: &'a BindingIdentifier<'a>,
) -> Result<(), WalkError> {
    let scope = tracker.current()?;
    tracker.declare_on_scope(
        scope,
        IdentName(ident.name.as_str()),
        ident.span,
        SymbolFlags::TypeImport,
        SymbolFlags::ImportBindingExcludes,
    )
}

/// Bind one value ES import identifier with Oxc's JS-module value-collision check.
pub(super) fn bind_value_import_ident<'a>(
    tracker: &mut RedeclTracker<'a, '_>,
    ident: &'a BindingIdentifier<'a>,
) -> Result<(), WalkError> {
    let scope = tracker.current()?;
    let name = IdentName(ident.name.as_str());
    if tracker.source_type().is_module()
        && !tracker.source_type().is_typescript()
        && scope.kind == ScopeKind::TopModule
        && let BindingLookup::Found(prev) = tracker.binding_in(scope, name)
        && prev
            .flags
            .intersects(SymbolFlags::Variable | SymbolFlags::Class | SymbolFlags::Function)
    {
        tracker.push_diag_span(prev.span);
    }
    tracker.declare_on_scope(
        scope,
        name,
        ident.span,
        SymbolFlags::Import,
        SymbolFlags::ImportBindingExcludes,
    )
}

/// Bind all specifiers of an ES `ImportDeclaration` in the current scope.
pub(super) fn bind_import_decl<'a>(
    tracker: &mut RedeclTracker<'a, '_>,
    decl: &'a ImportDeclaration<'a>,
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
            bind_type_import_ident(tracker, ident)?;
        } else {
            bind_value_import_ident(tracker, ident)?;
        }
    }
    Ok(())
}

/// Bind a TypeScript `import x = require(...)` / `import x = A.B` declaration.
pub(super) fn bind_ts_import_equals<'a>(
    tracker: &mut RedeclTracker<'a, '_>,
    decl: &'a TSImportEqualsDeclaration<'a>,
) -> Result<(), WalkError> {
    bind_value_import_ident(tracker, &decl.id)
}

/// Bind a TypeScript `type T = ...` declaration.
pub(super) fn bind_ts_type_alias<'a>(
    tracker: &mut RedeclTracker<'a, '_>,
    decl: &'a TSTypeAliasDeclaration<'a>,
) -> Result<(), WalkError> {
    let scope = tracker.current()?;
    let includes = if decl.declare {
        SymbolFlags::TypeAlias | SymbolFlags::Ambient
    } else {
        SymbolFlags::TypeAlias
    };
    tracker.declare_on_scope(
        scope,
        IdentName(decl.id.name.as_str()),
        decl.id.span,
        includes,
        SymbolFlags::TypeAliasExcludes,
    )
}

/// Bind a TypeScript `interface I { ... }` declaration (allows interface/class merging).
pub(super) fn bind_ts_interface<'a>(
    tracker: &mut RedeclTracker<'a, '_>,
    decl: &'a TSInterfaceDeclaration<'a>,
) -> Result<(), WalkError> {
    let scope = tracker.current()?;
    let includes = if decl.declare {
        SymbolFlags::Interface | SymbolFlags::Ambient
    } else {
        SymbolFlags::Interface
    };
    tracker.declare_on_scope(
        scope,
        IdentName(decl.id.name.as_str()),
        decl.id.span,
        includes,
        SymbolFlags::InterfaceExcludes,
    )
}

/// Bind a TypeScript `enum` / `const enum` declaration.
pub(super) fn bind_ts_enum<'a>(
    tracker: &mut RedeclTracker<'a, '_>,
    decl: &'a TSEnumDeclaration<'a>,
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
        IdentName(decl.id.name.as_str()),
        decl.id.span,
        includes,
        excludes,
    )
}

/// Bind a TypeScript `namespace N { ... }` declaration if named by an identifier.
pub(super) fn bind_ts_module<'a>(
    tracker: &mut RedeclTracker<'a, '_>,
    decl: &'a TSModuleDeclaration<'a>,
) -> Result<(), WalkError> {
    let TSModuleDeclarationName::Identifier(id) = &decl.id else {
        return Ok(());
    };
    let scope = tracker.current()?;
    let (mut includes, excludes) = match tracker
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
    tracker.declare_on_scope(
        scope,
        IdentName(id.name.as_str()),
        id.span,
        includes,
        excludes,
    )
}

/// Declare every identifier in one parameter pattern into `scope`.
pub(super) fn bind_param_pattern<'a>(
    tracker: &mut RedeclTracker<'a, '_>,
    scope: ScopeFrame,
    pat: &'a BindingPattern<'a>,
    excludes: SymbolFlags,
) -> Result<(), WalkError> {
    for ident in BindingPatIter::new(pat) {
        tracker.declare_on_scope(
            scope,
            IdentName(ident.name.as_str()),
            ident.span,
            SymbolFlags::FunctionScopedVariable,
            excludes,
        )?;
    }
    Ok(())
}

/// Bind formal parameters into the active `Function` scope and reject illegal duplicate names.
pub(super) fn bind_formal_params<'a>(
    tracker: &mut RedeclTracker<'a, '_>,
    params: &'a FormalParameters<'a>,
    strict: ScriptStrictness,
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
        bind_param_pattern(tracker, scope, &item.pattern, excludes)?;
    }
    if let Some(rest) = &params.rest {
        let rest_excludes =
            SymbolFlags::FunctionScopedVariable | SymbolFlags::FunctionScopedVariableExcludes;
        bind_param_pattern(tracker, scope, &rest.rest.argument, rest_excludes)?;
    }
    Ok(())
}

/// Bind a `CatchParameter` into the active `Catch` scope following ECMAScript/Oxc rules.
pub(super) fn bind_catch_param<'a>(
    tracker: &mut RedeclTracker<'a, '_>,
    param: &'a CatchParameter<'a>,
) -> Result<(), WalkError> {
    let scope = tracker.current()?;
    if let BindingPattern::BindingIdentifier(ident) = &param.pattern {
        tracker.record(
            scope,
            IdentName(ident.name.as_str()),
            SymbolFlags::FunctionScopedVariable | SymbolFlags::CatchVariable,
            ident.span,
        );
        return Ok(());
    }
    for ident in BindingPatIter::new(&param.pattern) {
        tracker.declare_on_scope(
            scope,
            IdentName(ident.name.as_str()),
            ident.span,
            SymbolFlags::BlockScopedVariable | SymbolFlags::CatchVariable,
            SymbolFlags::BlockScopedVariableExcludes,
        )?;
    }
    Ok(())
}
