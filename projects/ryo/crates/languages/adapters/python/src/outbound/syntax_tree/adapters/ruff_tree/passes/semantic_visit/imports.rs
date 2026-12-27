//! Import statement semantic visitors for `ruff_tree`.

use super::super::super::constants::{FUTURE_MODULE, WILDCARD_IMPORT};
use super::super::super::types::IdentSlice;
use super::super::semantic_driver::SemanticDriver;
use super::super::semantic_types::OccSite;
use ruff_python_ast::helpers as ast_helpers;
use ruff_python_ast::name::QualifiedName;
use ruff_python_ast::{NodeKind as RuffNodeKind, StmtImport, StmtImportFrom};
use ruff_python_semantic::{
    BindingFlags, BindingKind, FromImport, Import, StarImport, SubmoduleImport,
};
use ruff_text_size::Ranged as _;

/// Visit `import a, b.c, d as e`.
pub(super) fn visit_import<'ast>(driver: &mut SemanticDriver<'ast>, imp: &'ast StmtImport) {
    let scope = driver.semantic.scope_id;
    for alias in &imp.names {
        driver.record_scope(alias.range());
        let mut flags = BindingFlags::EXTERNAL;
        if alias.asname.is_some() {
            flags.insert(BindingFlags::ALIAS);
        }
        let (bound, kind) = if let Some(asname) = &alias.asname {
            let qname = QualifiedName::user_defined(alias.name.as_str());
            if let Some(&first) = qname.segments().first() {
                driver.semantic.add_module(first);
            }
            (
                IdentSlice(asname.as_str()),
                BindingKind::Import(Import {
                    qualified_name: Box::new(qname),
                }),
            )
        } else if let Some((top, rest)) = alias.name.as_str().split_once('.') {
            debug_assert!(!rest.is_empty(), "dotted import carries submodule");
            driver.semantic.add_module(top);
            let qname = QualifiedName::user_defined(alias.name.as_str());
            (
                IdentSlice(top),
                BindingKind::SubmoduleImport(SubmoduleImport {
                    qualified_name: Box::new(qname),
                }),
            )
        } else {
            driver.semantic.add_module(alias.name.as_str());
            let qname = QualifiedName::user_defined(alias.name.as_str());
            (
                IdentSlice(alias.name.as_str()),
                BindingKind::Import(Import {
                    qualified_name: Box::new(qname),
                }),
            )
        };
        driver.bind_in_scope(
            scope,
            bound,
            alias.range(),
            kind,
            flags,
            OccSite {
                range: alias.range(),
                kind: RuffNodeKind::Alias,
            },
        );
    }
}

/// Visit `from pkg import name as alias` and `from __future__ import annotations`.
pub(super) fn visit_import_from<'ast>(
    driver: &mut SemanticDriver<'ast>,
    imp: &'ast StmtImportFrom,
) {
    let scope = driver.semantic.scope_id;
    let is_future = imp.level == 0 && imp.module.as_deref() == Some(FUTURE_MODULE);
    if let Some(module) = &imp.module
        && imp.level == 0
    {
        let top = module.as_str().split('.').next().unwrap_or(module.as_str());
        driver.semantic.add_module(top);
    }
    for alias in &imp.names {
        driver.record_scope(alias.range());
        if alias.name.as_str() == WILDCARD_IMPORT {
            driver
                .semantic
                .current_scope_mut()
                .add_star_import(StarImport {
                    level: imp.level,
                    module: imp.module.as_deref(),
                });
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
        let kind = if is_future {
            BindingKind::FutureImport
        } else {
            let qname = ast_helpers::collect_import_from_member(
                imp.level,
                imp.module.as_deref(),
                alias.name.as_str(),
            );
            BindingKind::FromImport(FromImport {
                qualified_name: Box::new(qname),
            })
        };
        driver.bind_in_scope(
            scope,
            IdentSlice(bound.as_str()),
            alias.range(),
            kind,
            flags,
            OccSite {
                range: alias.range(),
                kind: RuffNodeKind::Alias,
            },
        );
    }
}
