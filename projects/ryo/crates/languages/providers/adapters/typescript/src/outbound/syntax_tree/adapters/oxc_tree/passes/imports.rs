//! Pure-AST ES import map construction and lazy `QualifiedName` resolution without eager `Scoping`.

use super::super::constants::DEFAULT_EXPORT_SUFFIX;
use super::super::types::{SourceText, StaticNameBytes, TextScratch};
use oxc_ast::AstKind;
use oxc_ast::ast::{
    BindingIdentifier, Expression, IdentifierReference, ImportDeclarationSpecifier, Program,
    Statement,
};
use oxc_semantic::SymbolId;
use rustc_hash::{FxBuildHasher, FxHashMap};

/// Local ES import identifier name used as key in `ImportBindings`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(in super::super) struct LocalImportName<'a>(pub &'a str);

/// Dense entry index in `ImportBindings::entries`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(in super::super) struct ImportEntryIdx(pub u32);

/// Next entry index in `ImportBindings::entries` sharing the same local identifier name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum ImportNext {
    /// Last import entry for this local identifier name.
    End,
    /// Dense index of the next import entry in `ImportBindings::entries`.
    Index(ImportEntryIdx),
}

/// Export selector for an ES import binding without duplicating the module specifier prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum ImportExportName<'ast> {
    /// Named ES import specifier (`import { imported as local } from "mod"`).
    Named(SourceText<'ast>),
    /// Default ES import specifier (`import local from "mod"` -> `<mod>.default`).
    Default,
    /// Namespace ES import specifier (`import * as ns from "mod"` -> `<mod>`).
    Namespace,
}

/// Compact ES import target referencing one shared module specifier in `ImportBindings::modules`.
#[derive(Clone, Copy)]
pub(in super::super) struct ImportTarget<'ast> {
    /// Borrowed local binding identifier whose `symbol_id` cell tracks the active `Scoping`.
    pub local: &'ast BindingIdentifier<'ast>,
    /// Shared module specifier index in `ImportBindings::modules`.
    pub module: ModuleSpecId,
    /// Imported export selector (`Named`, `Default`, or `Namespace`).
    pub export: ImportExportName<'ast>,
    /// Optional chain link to another import specifier sharing the same local name.
    pub next: ImportNext,
}

/// Dense index into `ImportBindings::modules` for O(1) shared module-specifier lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(in super::super) struct ModuleSpecId(pub u32);

/// Shared-prefix ES import map (`O(K + L)` memory, pure AST, zero `oxc_semantic` dependency).
pub(in super::super) struct ImportBindings<'ast> {
    /// Deduplicated module specifier slices borrowed directly from the Oxc arena.
    pub modules: Vec<SourceText<'ast>>,
    /// Flat pool of import specifier entries.
    pub entries: Vec<ImportTarget<'ast>>,
    /// Head entry index in `entries` keyed by local identifier name.
    pub by_name: FxHashMap<LocalImportName<'ast>, ImportEntryIdx>,
}

/// Outcome of probing `ImportBindings` by local identifier name without invoking `oxc_semantic`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum ImportNameLookup {
    /// No top-level ES import declaration binds this local identifier name.
    Absent,
    /// Head index in `ImportBindings::entries` for this local identifier name.
    Head(ImportEntryIdx),
}

/// Outcome of resolving a specific `SymbolId` against `ImportBindings`.
#[derive(Clone, Copy)]
pub(in super::super) enum ImportSymbolMatch<'ast> {
    /// Symbol is not an ES import specifier in `ImportBindings`.
    Absent,
    /// Symbol matches a concrete ES import specifier.
    Found(ImportTarget<'ast>),
}

/// Upper bound on retained member-segment scratch capacity for `QualifiedName` extraction.
pub(in super::super) const QNAME_PARTS_RETAIN_CAP: usize = 64_usize;

/// Check in O(1) whether any top-level ES import binds `local_name` (zero `oxc_semantic`).
#[inline]
pub(in super::super) fn lookup_import_name(
    table: &ImportBindings<'_>,
    local_name: LocalImportName<'_>,
) -> ImportNameLookup {
    if let Some(&head) = table.by_name.get(&local_name) {
        ImportNameLookup::Head(head)
    } else {
        ImportNameLookup::Absent
    }
}

/// Resolve `sym` along the same-name chain starting at `cursor`.
pub(in super::super) fn match_import_symbol<'ast>(
    table: &ImportBindings<'ast>,
    mut cursor: ImportNext,
    sym: SymbolId,
) -> ImportSymbolMatch<'ast> {
    while let ImportNext::Index(idx) = cursor {
        let Ok(slot) = usize::try_from(idx.0) else {
            break;
        };
        let Some(&entry) = table.entries.get(slot) else {
            break;
        };
        if entry.local.symbol_id.get() == Some(sym) {
            return ImportSymbolMatch::Found(entry);
        }
        cursor = entry.next;
    }
    ImportSymbolMatch::Absent
}

/// Cohesive builder collecting top-level ES import specifiers into an `ImportBindings`.
struct ImportCollector<'ast> {
    /// Interned unique module specifier strings.
    modules: Vec<SourceText<'ast>>,
    /// Lookup from module specifier string to its dense `ModuleSpecId`.
    module_ids: FxHashMap<SourceText<'ast>, ModuleSpecId>,
    /// Collected import binding entries.
    entries: Vec<ImportTarget<'ast>>,
    /// Head index in `entries` per local identifier name.
    by_name: FxHashMap<LocalImportName<'ast>, ImportEntryIdx>,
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
                    ImportExportName::Named(SourceText(item.imported.name().as_str())),
                ),
                ImportDeclarationSpecifier::ImportDefaultSpecifier(item) => {
                    (&item.local, ImportExportName::Default)
                }
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(item) => {
                    (&item.local, ImportExportName::Namespace)
                }
            };
            let Ok(raw_idx) = u32::try_from(self.entries.len()) else {
                continue;
            };
            let idx = ImportEntryIdx(raw_idx);
            let name = LocalImportName(local.name.as_str());
            let next = match self.by_name.insert(name, idx) {
                Some(prev) => ImportNext::Index(prev),
                None => ImportNext::End,
            };
            self.entries.push(ImportTarget {
                local,
                module,
                export,
                next,
            });
        }
    }
}

/// Collect ES import declarations into an O(K + L) shared-prefix `ImportBindings` (pure AST, zero `oxc_semantic`).
pub(in super::super) fn collect_imports<'ast>(
    program: &'ast Program<'ast>,
) -> ImportBindings<'ast> {
    let mut collector = ImportCollector {
        modules: Vec::with_capacity(8),
        module_ids: FxHashMap::with_hasher(FxBuildHasher),
        entries: Vec::with_capacity(8),
        by_name: FxHashMap::with_hasher(FxBuildHasher),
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
        let spec_str = SourceText(decl.source.value.as_str());
        let mod_id = if let Some(&existing) = collector.module_ids.get(&spec_str) {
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
    ImportBindings {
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
    parts: &mut Vec<SourceText<'ast>>,
) -> QNameRoot<'ast> {
    parts.clear();
    if let AstKind::IdentifierReference(ident) = kind {
        return QNameRoot::Ident(ident);
    }
    if let AstKind::StaticMemberExpression(member) = kind {
        parts.push(SourceText(member.property.name.as_str()));
        let mut cur = member.object.without_parentheses();
        loop {
            if let Expression::Identifier(ident) = cur {
                return QNameRoot::Ident(ident.as_ref());
            }
            if let Expression::StaticMemberExpression(inner) = cur {
                parts.push(SourceText(inner.property.name.as_str()));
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
    imports: &ImportBindings<'a>,
) -> StaticNameBytes<SourceText<'a>> {
    match import_match {
        ImportSymbolMatch::Found(entry) => {
            if matches!(entry.export, ImportExportName::Namespace)
                && let Ok(slot) = usize::try_from(entry.module.0)
                && let Some(&module) = imports.modules.get(slot)
            {
                return StaticNameBytes::Found(module);
            }
            StaticNameBytes::Absent
        }
        ImportSymbolMatch::Absent => StaticNameBytes::Found(SourceText(root.name.as_str())),
    }
}

/// Write scope-aware `QualifiedName` into `scratch` without invoking caller callbacks under a borrow.
pub(in super::super) fn write_qualified_name_str(
    root: &IdentifierReference<'_>,
    parts: &[SourceText<'_>],
    import_match: ImportSymbolMatch<'_>,
    imports: &ImportBindings<'_>,
    scratch: &mut TextScratch,
) {
    scratch.0.clear();
    if let ImportSymbolMatch::Found(entry) = import_match
        && let Ok(slot) = usize::try_from(entry.module.0)
        && let Some(&module) = imports.modules.get(slot)
    {
        scratch.0.push_str(module.0);
        match entry.export {
            ImportExportName::Named(exported) => {
                scratch.0.push('.');
                scratch.0.push_str(exported.0);
            }
            ImportExportName::Default => scratch.0.push_str(DEFAULT_EXPORT_SUFFIX),
            ImportExportName::Namespace => {}
        }
    } else {
        scratch.0.push_str(root.name.as_str());
    }
    for part in parts.iter().rev() {
        scratch.0.push('.');
        scratch.0.push_str(part.0);
    }
}
