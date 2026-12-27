//! Pure-AST ES import table construction and lazy `QualifiedName` resolution without eager `Scoping`.

use super::super::types::{ImportTable, ModuleSpecId, StaticNameBytes};
use oxc_ast::AstKind;
use oxc_ast::ast::{
    BindingIdentifier, Expression, IdentifierReference, ImportDeclarationSpecifier, Program,
    Statement,
};
use oxc_semantic::SymbolId;
use rustc_hash::FxHashMap;

/// Next entry index in `ImportTable::entries` sharing the same local identifier name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum ImportNext {
    /// Last import entry for this local identifier name.
    End,
    /// Dense index of the next import entry in `ImportTable::entries`.
    Index(u32),
}

/// Export selector for an ES import binding without duplicating the module specifier prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum ImportExportName<'ast> {
    /// Named ES import specifier (`import { imported as local } from "mod"`).
    Named(&'ast str),
    /// Default ES import specifier (`import local from "mod"` -> `<mod>.default`).
    Default,
    /// Namespace ES import specifier (`import * as ns from "mod"` -> `<mod>`).
    Namespace,
}

/// Compact ES import target referencing one shared module specifier in `ImportTable::modules`.
#[derive(Clone, Copy)]
pub(in super::super) struct ImportTarget<'ast> {
    /// Borrowed local binding identifier whose `symbol_id` cell tracks the active `Scoping`.
    pub local: &'ast BindingIdentifier<'ast>,
    /// Shared module specifier index in `ImportTable::modules`.
    pub module: ModuleSpecId,
    /// Imported export selector (`Named`, `Default`, or `Namespace`).
    pub export: ImportExportName<'ast>,
    /// Optional chain link to another import specifier sharing the same local name.
    pub next: ImportNext,
}

/// Outcome of probing `ImportTable` by local identifier name without invoking `oxc_semantic`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum ImportNameLookup {
    /// No top-level ES import declaration binds this local identifier name.
    Absent,
    /// Head index in `ImportTable::entries` for this local identifier name.
    Head(u32),
}

/// Outcome of resolving a specific `SymbolId` against `ImportTable`.
#[derive(Clone, Copy)]
pub(in super::super) enum ImportSymbolMatch<'ast> {
    /// Symbol is not an ES import specifier in `ImportTable`.
    Absent,
    /// Symbol matches a concrete ES import specifier.
    Found(ImportTarget<'ast>),
}

/// Upper bound on retained UTF-8 scratch capacity for `QualifiedName` materialization.
pub(in super::super) const QNAME_SCRATCH_RETAIN_BYTES: usize = 4_096_usize;

/// Upper bound on retained member-segment scratch capacity for `QualifiedName` extraction.
pub(in super::super) const QNAME_PARTS_RETAIN_CAP: usize = 64_usize;

/// Check in O(1) whether any top-level ES import binds `local_name` (zero `oxc_semantic`).
#[inline]
pub(in super::super) fn lookup_import_name(
    table: &ImportTable<'_>,
    local_name: &str,
) -> ImportNameLookup {
    table
        .by_name
        .get(local_name)
        .copied()
        .map_or(ImportNameLookup::Absent, ImportNameLookup::Head)
}

/// Resolve `sym` along the same-name chain starting at `cursor`.
pub(in super::super) fn match_import_symbol<'ast>(
    table: &ImportTable<'ast>,
    mut cursor: ImportNext,
    sym: SymbolId,
) -> ImportSymbolMatch<'ast> {
    while let ImportNext::Index(idx) = cursor {
        let Some(&entry) = table
            .entries
            .get(usize::try_from(idx).unwrap_or(usize::MAX))
        else {
            break;
        };
        if entry.local.symbol_id.get() == Some(sym) {
            return ImportSymbolMatch::Found(entry);
        }
        cursor = entry.next;
    }
    ImportSymbolMatch::Absent
}

/// Cohesive builder collecting top-level ES import specifiers into an `ImportTable`.
struct ImportCollector<'ast> {
    /// Interned unique module specifier strings.
    modules: Vec<&'ast str>,
    /// Lookup from module specifier string to its dense `ModuleSpecId`.
    module_ids: FxHashMap<&'ast str, ModuleSpecId>,
    /// Collected import binding entries.
    entries: Vec<ImportTarget<'ast>>,
    /// Head index in `entries` per local identifier name.
    by_name: FxHashMap<&'ast str, u32>,
}

impl<'ast> ImportCollector<'ast> {
    /// Record all specifiers from one ES `ImportDeclaration` referencing shared `module`.
    fn collect_decl_specifiers(
        &mut self,
        module: ModuleSpecId,
        specs: &'ast [ImportDeclarationSpecifier<'ast>],
    ) {
        for spec in specs {
            let (local, export) = match spec {
                ImportDeclarationSpecifier::ImportSpecifier(item) => (
                    &item.local,
                    ImportExportName::Named(item.imported.name().as_str()),
                ),
                ImportDeclarationSpecifier::ImportDefaultSpecifier(item) => {
                    (&item.local, ImportExportName::Default)
                }
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(item) => {
                    (&item.local, ImportExportName::Namespace)
                }
            };
            let Ok(idx) = u32::try_from(self.entries.len()) else {
                continue;
            };
            let name = local.name.as_str();
            let next = self
                .by_name
                .insert(name, idx)
                .map_or(ImportNext::End, ImportNext::Index);
            self.entries.push(ImportTarget {
                local,
                module,
                export,
                next,
            });
        }
    }
}

/// Collect ES import declarations into an O(K + L) shared-prefix `ImportTable` (pure AST, zero `oxc_semantic`).
pub(in super::super) fn collect_imports<'ast>(program: &'ast Program<'ast>) -> ImportTable<'ast> {
    let mut collector = ImportCollector {
        modules: Vec::with_capacity(8),
        module_ids: FxHashMap::default(),
        entries: Vec::with_capacity(8),
        by_name: FxHashMap::default(),
    };
    for stmt in &program.body {
        let Statement::ImportDeclaration(decl) = stmt else {
            continue;
        };
        let Some(specs) = decl.specifiers.as_ref() else {
            continue;
        };
        if specs.is_empty() {
            continue;
        }
        let spec_str = decl.source.value.as_str();
        let mod_id = if let Some(&existing) = collector.module_ids.get(spec_str) {
            existing
        } else {
            let Ok(raw_id) = u32::try_from(collector.modules.len()) else {
                continue;
            };
            let id = ModuleSpecId(raw_id);
            collector.modules.push(spec_str);
            collector.module_ids.extend([(spec_str, id)]);
            id
        };
        collector.collect_decl_specifiers(mod_id, specs);
    }
    ImportTable {
        modules: collector.modules,
        entries: collector.entries,
        by_name: collector.by_name,
    }
}

/// Syntactic root identifier extracted for `SyntaxProperty::QualifiedName` without `Scoping`.
#[derive(Clone, Copy)]
pub(in super::super) enum QNameRoot<'ast> {
    /// Node is neither an `IdentifierReference` nor a static member chain rooted at one.
    Absent,
    /// Root identifier reference (with reversed member names pushed into `parts`).
    Ident(&'ast IdentifierReference<'ast>),
}

/// Extract the syntactic root identifier and reversed static member names without `Scoping`.
pub(in super::super) fn extract_qname_root<'ast>(
    kind: AstKind<'ast>,
    parts: &mut Vec<&'ast str>,
) -> QNameRoot<'ast> {
    parts.clear();
    if let AstKind::IdentifierReference(ident) = kind {
        return QNameRoot::Ident(ident);
    }
    if let AstKind::StaticMemberExpression(member) = kind {
        parts.push(member.property.name.as_str());
        let mut cur = member.object.without_parentheses();
        loop {
            if let Expression::Identifier(ident) = cur {
                return QNameRoot::Ident(ident.as_ref());
            }
            if let Expression::StaticMemberExpression(inner) = cur {
                parts.push(inner.property.name.as_str());
                cur = inner.object.without_parentheses();
                continue;
            }
            parts.clear();
            return QNameRoot::Absent;
        }
    }
    QNameRoot::Absent
}

/// Return a direct borrowed `QualifiedName` slice when no dotted concatenation is required.
pub(in super::super) fn direct_qualified_name_str<'a>(
    root: &'a IdentifierReference<'a>,
    import_match: ImportSymbolMatch<'a>,
    imports: &ImportTable<'a>,
) -> StaticNameBytes<&'a str> {
    match import_match {
        ImportSymbolMatch::Found(entry) => {
            if matches!(entry.export, ImportExportName::Namespace)
                && let Some(&module) = imports
                    .modules
                    .get(usize::try_from(entry.module.0).unwrap_or(usize::MAX))
            {
                return StaticNameBytes::Found(module);
            }
            StaticNameBytes::Absent
        }
        ImportSymbolMatch::Absent => StaticNameBytes::Found(root.name.as_str()),
    }
}

/// Write scope-aware `QualifiedName` into `scratch` without invoking caller callbacks under a borrow.
pub(in super::super) fn write_qualified_name_str(
    root: &IdentifierReference<'_>,
    parts: &[&str],
    import_match: ImportSymbolMatch<'_>,
    imports: &ImportTable<'_>,
    scratch: &mut String,
) {
    scratch.clear();
    if let ImportSymbolMatch::Found(entry) = import_match
        && let Some(&module) = imports
            .modules
            .get(usize::try_from(entry.module.0).unwrap_or(usize::MAX))
    {
        scratch.push_str(module);
        match entry.export {
            ImportExportName::Named(exported) => {
                scratch.push('.');
                scratch.push_str(exported);
            }
            ImportExportName::Default => scratch.push_str(".default"),
            ImportExportName::Namespace => {}
        }
    } else {
        scratch.push_str(root.name.as_str());
    }
    for part in parts.iter().rev() {
        scratch.push('.');
        scratch.push_str(part);
    }
}
