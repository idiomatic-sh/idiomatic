//! Import statement semantic visitors for `ruff_tree`.

use super::super::super::constants::{FUTURE_MODULE, WILDCARD_IMPORT};
use super::super::super::types::{IdentSlice, QualifiedText};
use super::super::semantic_arena::OptIdent;
use super::super::semantic_driver::{BindSpec, SemanticDriver};
use super::super::semantic_types::{ArenaBindingKind, OccSite, QualPrefix};
use compact_str::CompactString;
use ruff_python_ast::{NodeKind as RuffNodeKind, StmtImport, StmtImportFrom};
use ruff_python_semantic::BindingFlags;
use ruff_text_size::Ranged as _;

/// Visit `import a, b.c, d as e`.
pub(super) fn visit_import<'ast>(driver: &mut SemanticDriver<'ast, '_>, imp: &'ast StmtImport) {
    let scope = driver.arena.scope_id;
    for alias in &imp.names {
        let mut flags = BindingFlags::EXTERNAL;
        if alias.asname.is_some() {
            flags.insert(BindingFlags::ALIAS);
        }
        let raw_name = alias.name.as_str();
        let (bound, kind, qual_prefix, import_module, import_last_segment) =
            if let Some(asname) = &alias.asname {
                let first = raw_name.split('.').next().unwrap_or(raw_name);
                let last = raw_name.rsplit('.').next().unwrap_or(raw_name);
                let prefix = driver
                    .arena
                    .intern_import_prefix(QualifiedText(CompactString::from(raw_name)));
                (
                    IdentSlice(asname.as_str()),
                    ArenaBindingKind::Import,
                    prefix,
                    OptIdent::Some(first),
                    OptIdent::Some(last),
                )
            } else if let Some((top, rest)) = raw_name.split_once('.') {
                debug_assert!(!rest.is_empty(), "dotted import carries submodule");
                let prefix = driver
                    .arena
                    .intern_import_prefix(QualifiedText(CompactString::from(top)));
                (
                    IdentSlice(top),
                    ArenaBindingKind::SubmoduleImport,
                    prefix,
                    OptIdent::Some(top),
                    OptIdent::None,
                )
            } else {
                let prefix = driver
                    .arena
                    .intern_import_prefix(QualifiedText(CompactString::from(raw_name)));
                (
                    IdentSlice(raw_name),
                    ArenaBindingKind::Import,
                    prefix,
                    OptIdent::Some(raw_name),
                    OptIdent::Some(raw_name),
                )
            };
        driver.bind_in_scope_with(BindSpec {
            target_scope: scope,
            name: bound,
            range: alias.range(),
            kind,
            extra_flags: flags,
            qual_prefix,
            import_module,
            import_last_segment,
            occ: OccSite {
                range: alias.range(),
                kind: RuffNodeKind::Alias,
            },
        });
    }
}

/// Visit `from pkg import name as alias` and `from __future__ import annotations`.
pub(super) fn visit_import_from<'ast>(
    driver: &mut SemanticDriver<'ast, '_>,
    imp: &'ast StmtImportFrom,
) {
    let scope = driver.arena.scope_id;
    let is_future = imp.level == 0 && imp.module.as_deref() == Some(FUTURE_MODULE);
    for alias in &imp.names {
        if alias.name.as_str() == WILDCARD_IMPORT {
            driver.arena.mark_star_import();
            continue;
        }
        let bound = alias.asname.as_ref().unwrap_or(&alias.name);
        let mut flags = BindingFlags::EXTERNAL;
        if alias.asname.is_some() {
            flags.insert(BindingFlags::ALIAS);
            if bound.as_str() == alias.name.as_str() {
                flags.insert(BindingFlags::EXPLICIT_EXPORT);
            }
        }
        let (kind, qual_prefix) = if is_future {
            (ArenaBindingKind::FutureImport, QualPrefix::NONE)
        } else if imp.level > 0 {
            (ArenaBindingKind::FromImport, QualPrefix::NONE)
        } else {
            let member = alias.name.as_str();
            let qtext = if let Some(module) = imp.module.as_deref() {
                let mut buf = CompactString::with_capacity(module.len() + 1 + member.len());
                buf.push_str(module);
                buf.push('.');
                buf.push_str(member);
                QualifiedText(buf)
            } else {
                QualifiedText(CompactString::from(member))
            };
            let prefix = driver.arena.intern_import_prefix(qtext);
            (ArenaBindingKind::FromImport, prefix)
        };
        driver.bind_in_scope_with(BindSpec {
            target_scope: scope,
            name: IdentSlice(bound.as_str()),
            range: alias.range(),
            kind,
            extra_flags: flags,
            qual_prefix,
            import_module: OptIdent::None,
            import_last_segment: OptIdent::None,
            occ: OccSite {
                range: alias.range(),
                kind: RuffNodeKind::Alias,
            },
        });
    }
}
