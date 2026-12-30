//! Import statement semantic visitors for `ruff_tree`.

use super::super::constants::{FUTURE_MODULE, WILDCARD_IMPORT};
use super::super::types::IdentSlice;
use super::semantic_arena::OptIdent;
use super::semantic_driver::{BindSpec, SemanticDriver};
use super::semantic_types::{
    ArenaBindingKind, ArenaHandleError, OccSite, OptModulePrefix, QualPrefix,
};
use ruff_python_ast::{NodeKind as RuffNodeKind, StmtImport, StmtImportFrom};
use ruff_python_semantic::BindingFlags;
use ruff_text_size::Ranged as _;

/// Classified binding metadata for one alias inside `import ...`.
struct ImportAliasSpec<'ast> {
    /// Local identifier bound in the importing scope.
    bound: IdentSlice<'ast>,
    /// Arena binding kind (`Import` vs `SubmoduleImport`).
    kind: ArenaBindingKind,
    /// Interned qualified-name prefix.
    qual_prefix: QualPrefix,
    /// Top-level module name for submodule alias tracking.
    import_module: OptIdent<'ast>,
    /// Final module segment for `import mod as alias` tracking.
    import_last_segment: OptIdent<'ast>,
}

/// Classified binding metadata for one alias inside `from ... import ...`.
struct FromImportBinding {
    /// Arena binding kind (`FutureImport` vs `FromImport`).
    kind: ArenaBindingKind,
    /// Interned qualified-name prefix.
    qual_prefix: QualPrefix,
}

/// Visit `import a, b.c, d as e`.
pub(super) fn visit_import<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    imp: &'ast StmtImport,
) -> Result<(), ArenaHandleError> {
    let scope = driver.arena.scope_id;
    for alias in &imp.names {
        let mut flags = BindingFlags::EXTERNAL;
        if alias.asname.is_some() {
            flags.insert(BindingFlags::ALIAS);
        }
        let raw_name = alias.name.as_str();
        let spec = if let Some(asname) = &alias.asname {
            let first = match raw_name.split('.').next() {
                Some(head) => head,
                None => raw_name,
            };
            let last = match raw_name.rsplit('.').next() {
                Some(tail) => tail,
                None => raw_name,
            };
            let prefix = driver.arena.intern_module_import(IdentSlice(raw_name))?;
            ImportAliasSpec {
                bound: IdentSlice(asname.as_str()),
                kind: ArenaBindingKind::Import,
                qual_prefix: prefix,
                import_module: OptIdent::Some(IdentSlice(first)),
                import_last_segment: OptIdent::Some(IdentSlice(last)),
            }
        } else if let Some((top, rest)) = raw_name.split_once('.') {
            debug_assert!(!rest.is_empty(), "dotted import carries submodule");
            let prefix = driver.arena.intern_module_import(IdentSlice(top))?;
            ImportAliasSpec {
                bound: IdentSlice(top),
                kind: ArenaBindingKind::SubmoduleImport,
                qual_prefix: prefix,
                import_module: OptIdent::Some(IdentSlice(top)),
                import_last_segment: OptIdent::None,
            }
        } else {
            let prefix = driver.arena.intern_module_import(IdentSlice(raw_name))?;
            ImportAliasSpec {
                bound: IdentSlice(raw_name),
                kind: ArenaBindingKind::Import,
                qual_prefix: prefix,
                import_module: OptIdent::Some(IdentSlice(raw_name)),
                import_last_segment: OptIdent::Some(IdentSlice(raw_name)),
            }
        };
        driver.bind_in_scope_with(BindSpec {
            target_scope: scope,
            name: spec.bound,
            range: alias.range(),
            kind: spec.kind,
            extra_flags: flags,
            qual_prefix: spec.qual_prefix,
            import_module: spec.import_module,
            import_last_segment: spec.import_last_segment,
            occ: OccSite {
                range: alias.range(),
                kind: RuffNodeKind::Alias,
            },
        })?;
    }
    Ok(())
}

/// Visit `from pkg import name as alias` and `from __future__ import annotations`.
pub(super) fn visit_import_from<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    imp: &'ast StmtImportFrom,
) -> Result<(), ArenaHandleError> {
    let scope = driver.arena.scope_id;
    let is_future = imp.level == 0 && imp.module.as_deref() == Some(FUTURE_MODULE);
    // Intern the shared module prefix ONCE per `StmtImportFrom` so `K` aliases retain `O(K + L)` bytes.
    let shared_module = if is_future || imp.level > 0 {
        OptModulePrefix::None
    } else if let Some(module) = imp.module.as_deref() {
        OptModulePrefix::Some(driver.arena.intern_module_prefix(IdentSlice(module))?)
    } else {
        OptModulePrefix::None
    };
    for alias in &imp.names {
        if alias.name.as_str() == WILDCARD_IMPORT {
            driver.arena.mark_star_import()?;
            continue;
        }
        let bound = match alias.asname.as_ref() {
            Some(asname) => asname,
            None => &alias.name,
        };
        let mut flags = BindingFlags::EXTERNAL;
        if alias.asname.is_some() {
            flags.insert(BindingFlags::ALIAS);
            if bound.as_str() == alias.name.as_str() {
                flags.insert(BindingFlags::EXPLICIT_EXPORT);
            }
        }
        let binding = if is_future {
            FromImportBinding {
                kind: ArenaBindingKind::FutureImport,
                qual_prefix: QualPrefix::NONE,
            }
        } else if imp.level > 0 {
            FromImportBinding {
                kind: ArenaBindingKind::FromImport,
                qual_prefix: QualPrefix::NONE,
            }
        } else {
            let member = IdentSlice(alias.name.as_str());
            let prefix = match shared_module {
                OptModulePrefix::Some(module_id) => {
                    driver.arena.intern_from_import(module_id, member)?
                }
                OptModulePrefix::None => driver.arena.intern_module_import(member)?,
            };
            FromImportBinding {
                kind: ArenaBindingKind::FromImport,
                qual_prefix: prefix,
            }
        };
        driver.bind_in_scope_with(BindSpec {
            target_scope: scope,
            name: IdentSlice(bound.as_str()),
            range: alias.range(),
            kind: binding.kind,
            extra_flags: flags,
            qual_prefix: binding.qual_prefix,
            import_module: OptIdent::None,
            import_last_segment: OptIdent::None,
            occ: OccSite {
                range: alias.range(),
                kind: RuffNodeKind::Alias,
            },
        })?;
    }
    Ok(())
}
