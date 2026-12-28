//! Lazy per-file Haskell import-resolution table for `SyntaxProperty::QualifiedName`.

use super::super::constants::{PRELUDE_EXPORTS, PRELUDE_MODULE};
use super::super::schemas;
use super::super::types::{HsFlatNode, HsNode, NodeSlot, QualifiedText, SourceText, SpanKey};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::Flag;
use ryo_parser_haskell::{HaskellField, HaskellLexKind, HaskellLexToken, HaskellNodeKind};

/// Parsed module import directives and implicit `Prelude` state.
struct ImportEnv {
    /// Whether `Prelude` is implicitly imported (lowered by `NoImplicitPrelude` or explicit `import Prelude`).
    implicit_prelude: Flag,
    /// Names explicitly hidden from `Prelude` via `import Prelude hiding (...)`.
    prelude_hidden: FxHashSet<Box<str>>,
    /// Map from module alias (or full module name) to canonical imported module name.
    module_aliases: FxHashMap<Box<str>, Box<str>>,
    /// Map from unqualified symbol name to canonical `Module.symbol` when explicitly imported.
    explicit_imports: FxHashMap<Box<str>, Box<str>>,
    /// Top-level locally declared names in this module (shadow Prelude/imports).
    local_top_decls: FxHashSet<Box<str>>,
}

/// Extract the unquoted identifier name from an `ImportName` node.
fn extract_import_item_name<'ast>(
    nodes: &[HsFlatNode],
    item: HsNode,
    source: SourceText<'ast>,
) -> &'ast str {
    let pflat = schemas::require_node(nodes, item);
    let end = u32::from(pflat.subtree_end());
    let mut idx = item.0.saturating_add(1_u32);
    while idx < end {
        let Some(&cflat) = nodes.get(schemas::u32_to_usize(idx)) else {
            break;
        };
        if matches!(
            cflat.kind(),
            HaskellNodeKind::Variable
                | HaskellNodeKind::Constructor
                | HaskellNodeKind::Operator
                | HaskellNodeKind::ConstructorOperator
                | HaskellNodeKind::Name
        ) {
            return schemas::flat_text(cflat, source);
        }
        if cflat.kind() == HaskellNodeKind::PrefixId
            && let NodeSlot::Present(sub) = schemas::first_child(nodes, HsNode(idx))
        {
            let sflat = schemas::require_node(nodes, sub);
            if matches!(
                sflat.kind(),
                HaskellNodeKind::Operator
                    | HaskellNodeKind::ConstructorOperator
                    | HaskellNodeKind::Variable
            ) {
                return schemas::flat_text(sflat, source);
            }
        }
        idx = u32::from(cflat.subtree_end());
    }
    ""
}

/// Resolution result for an unqualified Haskell identifier.
enum ResolvedName {
    /// Resolved canonical `Module.symbol` name.
    Found(QualifiedText),
    /// Unresolved, locally shadowed, or hidden identifier.
    None,
}

impl ImportEnv {
    /// Allocate an empty import environment with implicit `Prelude` enabled.
    fn empty() -> Self {
        Self {
            implicit_prelude: Flag::Raised,
            prelude_hidden: FxHashSet::with_hasher(FxBuildHasher),
            module_aliases: FxHashMap::with_hasher(FxBuildHasher),
            explicit_imports: FxHashMap::with_hasher(FxBuildHasher),
            local_top_decls: FxHashSet::with_hasher(FxBuildHasher),
        }
    }

    /// Lower `implicit_prelude` when any top-level `LANGUAGE` pragma enables `NoImplicitPrelude`.
    fn scan_pragmas(&mut self, nodes: &[HsFlatNode], source: SourceText<'_>) {
        let root_flat = schemas::require_node(nodes, HsNode(0_u32));
        let end = u32::from(root_flat.subtree_end());
        let mut idx = 1_u32;
        while idx < end {
            let Some(&cflat) = nodes.get(schemas::u32_to_usize(idx)) else {
                break;
            };
            if cflat.kind() == HaskellNodeKind::Pragma
                && schemas::flat_text(cflat, source)
                    .split_once("NoImplicitPrelude")
                    .is_some()
            {
                self.implicit_prelude = Flag::Lowered;
                return;
            }
            idx = u32::from(cflat.subtree_end());
        }
    }

    /// Record one `Import` declaration into `self`, reusing `qual_buf` for `Module.symbol` keys.
    fn record_import_decl(
        &mut self,
        nodes: &[HsFlatNode],
        tokens: &[HaskellLexToken],
        imp: HsNode,
        source: SourceText<'_>,
        qual_buf: &mut String,
    ) {
        let imp_flat = schemas::require_node(nodes, imp);
        if imp_flat.kind() != HaskellNodeKind::Import {
            return;
        }
        let NodeSlot::Present(mod_node) = schemas::child_by_field(nodes, imp, HaskellField::Module)
        else {
            return;
        };
        let mod_name = schemas::node_text(nodes, mod_node, source).trim_end_matches('.');
        let list_node = schemas::child_by_field(nodes, imp, HaskellField::Names);
        let imp_start = u32::from(imp_flat.start());
        let kw_end = match list_node {
            NodeSlot::Present(ln) => u32::from(schemas::require_node(nodes, ln).start()),
            NodeSlot::Absent => u32::from(imp_flat.end()),
        };
        let mut qualified = Flag::Lowered;
        let mut hiding = Flag::Lowered;
        let tok_start = tokens.partition_point(|tok| tok.start_u32() < imp_start);
        for tok in tokens.get(tok_start..).unwrap_or(&[]) {
            if tok.start_u32() >= kw_end {
                break;
            }
            if tok.kind == HaskellLexKind::KwQualified {
                qualified = Flag::Raised;
            } else if tok.kind == HaskellLexKind::KwHiding {
                hiding = Flag::Raised;
            } else {
                // Other import header token.
            }
        }
        if let NodeSlot::Present(alias_node) =
            schemas::child_by_field(nodes, imp, HaskellField::Alias)
        {
            let alias_name = schemas::node_text(nodes, alias_node, source).trim_end_matches('.');
            drop(
                self.module_aliases
                    .insert(alias_name.into(), mod_name.into()),
            );
        } else {
            drop(self.module_aliases.insert(mod_name.into(), mod_name.into()));
        }
        if mod_name == PRELUDE_MODULE {
            if hiding == Flag::Raised {
                if let NodeSlot::Present(list) = list_node {
                    let lflat = schemas::require_node(nodes, list);
                    let lend = u32::from(lflat.subtree_end());
                    let mut idx = list.0.saturating_add(1_u32);
                    while idx < lend {
                        let Some(&cflat) = nodes.get(schemas::u32_to_usize(idx)) else {
                            break;
                        };
                        if cflat.kind() == HaskellNodeKind::ImportName {
                            let name = extract_import_item_name(nodes, HsNode(idx), source);
                            if !name.is_empty() {
                                self.prelude_hidden.extend([Box::from(name)]);
                            }
                        }
                        idx = u32::from(cflat.subtree_end());
                    }
                }
            } else if qualified == Flag::Raised || !matches!(list_node, NodeSlot::Absent) {
                self.implicit_prelude = Flag::Lowered;
            } else {
                // Plain `import Prelude` keeps implicit Prelude active.
            }
        }
        if qualified == Flag::Lowered
            && hiding == Flag::Lowered
            && let NodeSlot::Present(list) = list_node
        {
            let lflat = schemas::require_node(nodes, list);
            let lend = u32::from(lflat.subtree_end());
            let mut idx = list.0.saturating_add(1_u32);
            while idx < lend {
                let Some(&cflat) = nodes.get(schemas::u32_to_usize(idx)) else {
                    break;
                };
                if cflat.kind() == HaskellNodeKind::ImportName {
                    let item = extract_import_item_name(nodes, HsNode(idx), source);
                    if !item.is_empty() {
                        qual_buf.clear();
                        qual_buf.push_str(mod_name);
                        qual_buf.push('.');
                        qual_buf.push_str(item);
                        drop(
                            self.explicit_imports
                                .insert(item.into(), qual_buf.as_str().into()),
                        );
                    }
                }
                idx = u32::from(cflat.subtree_end());
            }
        }
    }

    /// Record top-level value bindings declared in the current module.
    fn scan_top_level_decls(&mut self, nodes: &[HsFlatNode], source: SourceText<'_>) {
        let NodeSlot::Present(decls_node) =
            schemas::child_by_field(nodes, HsNode(0_u32), HaskellField::Declarations)
        else {
            return;
        };
        let dflat = schemas::require_node(nodes, decls_node);
        let dend = u32::from(dflat.subtree_end());
        let mut idx = decls_node.0.saturating_add(1_u32);
        while idx < dend {
            let Some(&decl) = nodes.get(schemas::u32_to_usize(idx)) else {
                break;
            };
            if matches!(
                decl.kind(),
                HaskellNodeKind::Function | HaskellNodeKind::Bind
            ) && let NodeSlot::Present(name_node) =
                schemas::child_by_field(nodes, HsNode(idx), HaskellField::Name)
            {
                let text = schemas::node_text(nodes, name_node, source);
                if !text.is_empty() {
                    self.local_top_decls.extend([Box::from(text)]);
                }
            }
            idx = u32::from(decl.subtree_end());
        }
    }

    /// Resolve a `Qualified` AST node (`Mod.sym`) against `self.module_aliases`.
    fn resolve_qualified(
        &self,
        nodes: &[HsFlatNode],
        node: HsNode,
        source: SourceText<'_>,
        qual_buf: &mut String,
    ) -> ResolvedName {
        if let (NodeSlot::Present(mod_node), NodeSlot::Present(id_node)) = (
            schemas::child_by_field(nodes, node, HaskellField::Module),
            schemas::child_by_field(nodes, node, HaskellField::Id),
        ) {
            let mod_text = schemas::node_text(nodes, mod_node, source).trim_end_matches('.');
            let id_text = schemas::node_text(nodes, id_node, source);
            let canonical_mod = self
                .module_aliases
                .get(mod_text)
                .map_or(mod_text, Box::as_ref);
            qual_buf.clear();
            qual_buf.push_str(canonical_mod);
            qual_buf.push('.');
            qual_buf.push_str(id_text);
            return ResolvedName::Found(QualifiedText(qual_buf.as_str().into()));
        }
        ResolvedName::None
    }

    /// Resolve an unqualified identifier against explicit imports and implicit `Prelude`.
    fn resolve_unqualified(
        &self,
        text: &str,
        prelude_set: &FxHashSet<&str>,
        qual_buf: &mut String,
    ) -> ResolvedName {
        if let Some(explicit) = self.explicit_imports.get(text) {
            return ResolvedName::Found(QualifiedText(explicit.as_ref().into()));
        }
        if self.implicit_prelude == Flag::Raised
            && prelude_set.contains(text)
            && !self.prelude_hidden.contains(text)
        {
            qual_buf.clear();
            qual_buf.push_str(PRELUDE_MODULE);
            qual_buf.push('.');
            qual_buf.push_str(text);
            return ResolvedName::Found(QualifiedText(qual_buf.as_str().into()));
        }
        ResolvedName::None
    }
}

/// Active local-scope binding stack with O(1) membership lookup.
struct LocalScopes {
    /// Flat stack of variable names bound across all active scope frames.
    names: Vec<Box<str>>,
    /// Saved `names.len()` mark for each open scope frame.
    frame_marks: Vec<usize>,
    /// Reference counts of currently active local variable names.
    counts: FxHashMap<Box<str>, usize>,
}

impl LocalScopes {
    /// Allocate an empty local-scope binding stack.
    fn empty() -> Self {
        Self {
            names: Vec::new(),
            frame_marks: Vec::new(),
            counts: FxHashMap::with_hasher(FxBuildHasher),
        }
    }

    /// Open a new lexical scope frame.
    fn enter_scope(&mut self) {
        self.frame_marks.push(self.names.len());
    }

    /// Bind `name` in the innermost active scope frame.
    fn bind(&mut self, name: &str) {
        if let Some(count) = self.counts.get_mut(name) {
            *count = count.saturating_add(1_usize);
        } else {
            let prev = self.counts.insert(name.into(), 1_usize);
            debug_assert!(prev.is_none(), "absent key checked before insert");
        }
        self.names.push(name.into());
    }

    /// Close the innermost scope frame and decrement reference counts for its bound variables.
    fn pop_scope(&mut self) {
        let Some(mark) = self.frame_marks.pop() else {
            return;
        };
        for name in self.names.drain(mark..) {
            let remove = if let Some(count) = self.counts.get_mut(name.as_ref()) {
                *count = count.saturating_sub(1_usize);
                *count == 0_usize
            } else {
                false
            };
            if remove {
                let removed = self.counts.remove(name.as_ref());
                debug_assert_eq!(
                    removed,
                    Some(0_usize),
                    "popped binding count should reach zero"
                );
            }
        }
    }

    /// Test whether `name` is currently shadowed by any active local binding or top-level decl.
    fn is_bound(&self, name: &str, env: &ImportEnv) -> Flag {
        if env.local_top_decls.contains(name) || self.counts.contains_key(name) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// One pending work item for iterative scope-aware Haskell name qualification.
enum QualifyStep {
    /// Visit a Haskell AST node.
    Visit(HsNode),
    /// Bind variable identifiers inside a pattern subtree into the active scope frame.
    BindPattern(HsNode),
    /// Pop the innermost local-binding scope frame after leaving its subtree.
    PopScope,
}

/// Explicit LIFO worklist for single-pass scope-aware Haskell name qualification.
struct QualifyStack {
    /// Pending work items.
    steps: Vec<QualifyStep>,
}

impl QualifyStack {
    /// Push direct AST children of `node` onto `self` in source pop order.
    fn push_ast_children(&mut self, nodes: &[HsFlatNode], node: HsNode) {
        let pflat = schemas::require_node(nodes, node);
        let pend = u32::from(pflat.subtree_end());
        let base = self.steps.len();
        let mut idx = node.0.saturating_add(1_u32);
        while idx < pend {
            let Some(&cflat) = nodes.get(schemas::u32_to_usize(idx)) else {
                break;
            };
            self.steps.push(QualifyStep::Visit(HsNode(idx)));
            idx = u32::from(cflat.subtree_end());
        }
        if let Some(pushed) = self.steps.get_mut(base..) {
            pushed.reverse();
        }
    }

    /// Push all direct children of a pattern node for iterative pattern-variable binding.
    fn push_pattern_children(&mut self, nodes: &[HsFlatNode], node: HsNode) {
        let pflat = schemas::require_node(nodes, node);
        let pend = u32::from(pflat.subtree_end());
        let mut idx = node.0.saturating_add(1_u32);
        while idx < pend {
            let Some(&cflat) = nodes.get(schemas::u32_to_usize(idx)) else {
                break;
            };
            self.steps.push(QualifyStep::BindPattern(HsNode(idx)));
            idx = u32::from(cflat.subtree_end());
        }
    }
}

/// Resolve scope-aware `SyntaxProperty::QualifiedName` for identifiers and qualified names.
pub(in super::super) fn collect_qualified_names(
    nodes: &[HsFlatNode],
    tokens: &[HaskellLexToken],
    source: SourceText<'_>,
) -> FxHashMap<SpanKey, QualifiedText> {
    let root = HsNode(0_u32);
    let mut env = ImportEnv::empty();
    let mut qual_buf = String::with_capacity(64_usize);
    env.scan_pragmas(nodes, source);
    if let NodeSlot::Present(imports_node) =
        schemas::child_by_field(nodes, root, HaskellField::Imports)
    {
        let iflat = schemas::require_node(nodes, imports_node);
        let iend = u32::from(iflat.subtree_end());
        let mut idx = imports_node.0.saturating_add(1_u32);
        while idx < iend {
            let Some(&cflat) = nodes.get(schemas::u32_to_usize(idx)) else {
                break;
            };
            env.record_import_decl(nodes, tokens, HsNode(idx), source, &mut qual_buf);
            idx = u32::from(cflat.subtree_end());
        }
    }
    env.scan_top_level_decls(nodes, source);

    let prelude_set: FxHashSet<&str> = PRELUDE_EXPORTS.iter().copied().collect();
    let mut out = FxHashMap::with_hasher(FxBuildHasher);
    let mut scopes = LocalScopes::empty();
    let mut stack = QualifyStack {
        steps: Vec::with_capacity(64_usize),
    };
    stack.steps.push(QualifyStep::Visit(root));

    while let Some(step) = stack.steps.pop() {
        let node = match step {
            QualifyStep::PopScope => {
                scopes.pop_scope();
                continue;
            }
            QualifyStep::BindPattern(pat_node) => {
                let pflat = schemas::require_node(nodes, pat_node);
                if pflat.kind() == HaskellNodeKind::Variable {
                    let text = schemas::flat_text(pflat, source);
                    if !text.is_empty() {
                        scopes.bind(text);
                    }
                } else {
                    stack.push_pattern_children(nodes, pat_node);
                }
                continue;
            }
            QualifyStep::Visit(node) => node,
        };
        let flat = schemas::require_node(nodes, node);
        let span = SpanKey::from(schemas::flat_span(flat));

        if flat.kind() == HaskellNodeKind::Qualified {
            if let ResolvedName::Found(resolved) =
                env.resolve_qualified(nodes, node, source, &mut qual_buf)
            {
                drop(out.insert(span, resolved));
            }
            continue;
        }

        if matches!(
            flat.kind(),
            HaskellNodeKind::Variable
                | HaskellNodeKind::Constructor
                | HaskellNodeKind::Operator
                | HaskellNodeKind::ConstructorOperator
        ) {
            let text = schemas::flat_text(flat, source);
            if scopes.is_bound(text, &env) == Flag::Lowered
                && let ResolvedName::Found(resolved) =
                    env.resolve_unqualified(text, &prelude_set, &mut qual_buf)
            {
                drop(out.insert(span, resolved));
            }
            continue;
        }

        let introduces_scope = matches!(
            flat.kind(),
            HaskellNodeKind::Function
                | HaskellNodeKind::Lambda
                | HaskellNodeKind::Alternative
                | HaskellNodeKind::LetIn
                | HaskellNodeKind::Do
                | HaskellNodeKind::ListComprehension
        );
        if introduces_scope {
            scopes.enter_scope();
            stack.steps.push(QualifyStep::PopScope);
        }

        stack.push_ast_children(nodes, node);

        if introduces_scope {
            if let NodeSlot::Present(pats) =
                schemas::child_by_field(nodes, node, HaskellField::Patterns)
            {
                stack.steps.push(QualifyStep::BindPattern(pats));
            }
            if let NodeSlot::Present(pat) =
                schemas::child_by_field(nodes, node, HaskellField::Pattern)
            {
                stack.steps.push(QualifyStep::BindPattern(pat));
            }
        }
    }
    out
}
