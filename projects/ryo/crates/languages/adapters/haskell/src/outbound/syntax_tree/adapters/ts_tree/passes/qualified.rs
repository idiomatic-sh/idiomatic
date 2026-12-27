//! Lazy per-file Haskell import-resolution table for `SyntaxProperty::QualifiedName`.

use super::super::constants::{PRELUDE_EXPORTS, PRELUDE_MODULE};
use super::super::schemas;
use super::super::types::{GrammarTables, QualifiedText, RootNodeId, SourceText, SpanKey};
use crate::domain::labels::types::Field;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::Flag;
use tree_sitter::{Node as TsNode, Tree};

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

/// Extract the unquoted identifier name from an `import_name` node.
fn extract_import_item_name<'ast>(item: TsNode<'ast>, source: SourceText<'ast>) -> &'ast str {
    let mut cursor = item.walk();
    if cursor.goto_first_child() {
        for _ in 0_usize..item.child_count() {
            let child = cursor.node();
            if matches!(
                child.kind(),
                "variable" | "constructor" | "operator" | "constructor_operator" | "name"
            ) {
                return schemas::node_text(child, source);
            }
            if child.kind() == "prefix_id"
                && let Some(sub) = child.named_child(0_u32)
                && matches!(sub.kind(), "operator" | "constructor_operator" | "variable")
            {
                return schemas::node_text(sub, source);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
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
    fn scan_pragmas(&mut self, root: TsNode<'_>, source: SourceText<'_>) {
        let mut cursor = root.walk();
        if cursor.goto_first_child() {
            for _ in 0_usize..root.child_count() {
                let child = cursor.node();
                if child.kind() == "pragma"
                    && schemas::node_text(child, source)
                        .split_once("NoImplicitPrelude")
                        .is_some()
                {
                    self.implicit_prelude = Flag::Lowered;
                    return;
                }
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
    }

    /// Record one `import` declaration into `self`, reusing `qual_buf` for `Module.symbol` keys.
    fn record_import_decl(
        &mut self,
        imp: TsNode<'_>,
        source: SourceText<'_>,
        tables: &GrammarTables,
        qual_buf: &mut String,
    ) {
        if imp.kind() != "import" {
            return;
        }
        let mod_field = schemas::ts_field_id_for(tables, Field::Module);
        let alias_field = schemas::ts_field_id_for(tables, Field::Alias);
        let names_field = schemas::ts_field_id_for(tables, Field::Names);
        let Some(mod_node) = imp.child_by_field_id(mod_field) else {
            return;
        };
        let mod_name = schemas::node_text(mod_node, source).trim_end_matches('.');
        let mut qualified = Flag::Lowered;
        let mut hiding = Flag::Lowered;
        let mut kw_cursor = imp.walk();
        if kw_cursor.goto_first_child() {
            for _ in 0_usize..imp.child_count() {
                let child = kw_cursor.node();
                if !child.is_named() {
                    match schemas::node_text(child, source) {
                        "qualified" => qualified = Flag::Raised,
                        "hiding" => hiding = Flag::Raised,
                        _ => {}
                    }
                }
                if !kw_cursor.goto_next_sibling() {
                    break;
                }
            }
        }
        if let Some(alias_node) = imp.child_by_field_id(alias_field) {
            let alias_name = schemas::node_text(alias_node, source).trim_end_matches('.');
            drop(
                self.module_aliases
                    .insert(alias_name.into(), mod_name.into()),
            );
        } else {
            drop(self.module_aliases.insert(mod_name.into(), mod_name.into()));
        }
        let list_node = imp.child_by_field_id(names_field);
        if mod_name == PRELUDE_MODULE {
            if hiding == Flag::Raised {
                if let Some(list) = list_node {
                    let mut list_cursor = list.walk();
                    if list_cursor.goto_first_child() {
                        for _ in 0_usize..list.child_count() {
                            let child = list_cursor.node();
                            if child.kind() == "import_name" {
                                let name = extract_import_item_name(child, source);
                                if !name.is_empty() {
                                    self.prelude_hidden.extend([Box::from(name)]);
                                }
                            }
                            if !list_cursor.goto_next_sibling() {
                                break;
                            }
                        }
                    }
                }
            } else if qualified == Flag::Raised || list_node.is_some() {
                self.implicit_prelude = Flag::Lowered;
            } else {
                // Plain `import Prelude` keeps implicit Prelude active.
            }
        }
        if qualified == Flag::Lowered
            && hiding == Flag::Lowered
            && let Some(list) = list_node
        {
            let mut list_cursor = list.walk();
            if list_cursor.goto_first_child() {
                for _ in 0_usize..list.child_count() {
                    let child = list_cursor.node();
                    if child.kind() == "import_name" {
                        let item = extract_import_item_name(child, source);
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
                    if !list_cursor.goto_next_sibling() {
                        break;
                    }
                }
            }
        }
    }

    /// Record top-level value bindings declared in the current module.
    fn scan_top_level_decls(
        &mut self,
        root: TsNode<'_>,
        source: SourceText<'_>,
        tables: &GrammarTables,
    ) {
        let decls_field = schemas::ts_field_id_for(tables, Field::Declarations);
        let name_field = schemas::ts_field_id_for(tables, Field::Name);
        let Some(decls_node) = root.child_by_field_id(decls_field) else {
            return;
        };
        let mut cursor = decls_node.walk();
        if cursor.goto_first_child() {
            for _ in 0_usize..decls_node.child_count() {
                let decl = cursor.node();
                if matches!(decl.kind(), "function" | "bind")
                    && let Some(name_node) = decl.child_by_field_id(name_field)
                {
                    let text = schemas::node_text(name_node, source);
                    if !text.is_empty() {
                        self.local_top_decls.extend([Box::from(text)]);
                    }
                }
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
    }

    /// Resolve a `qualified` AST node (`Mod.sym`) against `self.module_aliases`.
    fn resolve_qualified(
        &self,
        node: TsNode<'_>,
        mod_field: u16,
        id_field: u16,
        source: SourceText<'_>,
        qual_buf: &mut String,
    ) -> ResolvedName {
        if let (Some(mod_node), Some(id_node)) = (
            node.child_by_field_id(mod_field),
            node.child_by_field_id(id_field),
        ) {
            let mod_text = schemas::node_text(mod_node, source).trim_end_matches('.');
            let id_text = schemas::node_text(id_node, source);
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

/// Active local-scope binding stack with O(1) membership lookup and zero per-scope `Vec` allocations.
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
enum QualifyStep<'a> {
    /// Visit a Haskell AST node.
    Visit(TsNode<'a>),
    /// Bind variable identifiers inside a pattern subtree into the active scope frame.
    BindPattern(TsNode<'a>),
    /// Pop the innermost local-binding scope frame after leaving its subtree.
    PopScope,
}

/// Explicit LIFO worklist for single-pass scope-aware Haskell name qualification.
struct QualifyStack<'a> {
    /// Pending work items.
    steps: Vec<QualifyStep<'a>>,
}

impl<'a> QualifyStack<'a> {
    /// Push AST children of `node` onto `self` in source pop order.
    fn push_ast_children(&mut self, node: TsNode<'a>, tables: &GrammarTables) {
        let mut cursor = node.walk();
        if cursor.goto_first_child() {
            let base = self.steps.len();
            for _ in 0_usize..node.child_count() {
                let child = cursor.node();
                if schemas::is_ast(tables, child.kind_id()) == Flag::Raised {
                    self.steps.push(QualifyStep::Visit(child));
                }
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
            if let Some(pushed) = self.steps.get_mut(base..) {
                pushed.reverse();
            }
        }
    }

    /// Push all direct children of a pattern node for iterative pattern-variable binding.
    fn push_pattern_children(&mut self, node: TsNode<'a>) {
        let mut cursor = node.walk();
        if cursor.goto_first_child() {
            for _ in 0_usize..node.child_count() {
                self.steps.push(QualifyStep::BindPattern(cursor.node()));
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
    }
}

/// Resolve scope-aware `SyntaxProperty::QualifiedName` for identifiers and qualified names.
pub(in super::super) fn collect_qualified_names(
    tree: &Tree,
    source: SourceText<'_>,
    tables: &GrammarTables,
) -> FxHashMap<SpanKey, QualifiedText> {
    let root = tree.root_node();
    let mut env = ImportEnv::empty();
    let mut qual_buf = String::with_capacity(64_usize);
    env.scan_pragmas(root, source);
    let imports_field = schemas::ts_field_id_for(tables, Field::Imports);
    if let Some(imports_node) = root.child_by_field_id(imports_field) {
        let mut cursor = imports_node.walk();
        if cursor.goto_first_child() {
            for _ in 0_usize..imports_node.child_count() {
                env.record_import_decl(cursor.node(), source, tables, &mut qual_buf);
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
    }
    env.scan_top_level_decls(root, source, tables);

    let prelude_set: FxHashSet<&str> = PRELUDE_EXPORTS.iter().copied().collect();
    let mut out = FxHashMap::with_hasher(FxBuildHasher);
    let mut scopes = LocalScopes::empty();
    let mod_field = schemas::ts_field_id_for(tables, Field::Module);
    let id_field = schemas::ts_field_id_for(tables, Field::Id);
    let pat_list_field = schemas::ts_field_id_for(tables, Field::Patterns);
    let single_pat_field = schemas::ts_field_id_for(tables, Field::Pattern);
    let source_len = schemas::to_offset(source.0.len());
    let root_id = RootNodeId(root.id());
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
                if pat_node.kind() == "variable" {
                    let text = schemas::node_text(pat_node, source);
                    if !text.is_empty() {
                        scopes.bind(text);
                    }
                } else {
                    stack.push_pattern_children(pat_node);
                }
                continue;
            }
            QualifyStep::Visit(node) => node,
        };
        let kind = node.kind();
        let span = SpanKey::from(schemas::node_span(node, root_id, source_len));

        if kind == "qualified" {
            if let ResolvedName::Found(resolved) =
                env.resolve_qualified(node, mod_field, id_field, source, &mut qual_buf)
            {
                drop(out.insert(span, resolved));
            }
            continue;
        }

        if matches!(
            kind,
            "variable" | "constructor" | "operator" | "constructor_operator"
        ) {
            let text = schemas::node_text(node, source);
            if scopes.is_bound(text, &env) == Flag::Lowered
                && let ResolvedName::Found(resolved) =
                    env.resolve_unqualified(text, &prelude_set, &mut qual_buf)
            {
                drop(out.insert(span, resolved));
            }
            continue;
        }

        let introduces_scope = matches!(
            kind,
            "function" | "lambda" | "alternative" | "let_in" | "do" | "list_comprehension"
        );
        if introduces_scope {
            scopes.enter_scope();
            stack.steps.push(QualifyStep::PopScope);
        }

        stack.push_ast_children(node, tables);

        if introduces_scope {
            if let Some(pats) = node.child_by_field_id(pat_list_field) {
                stack.steps.push(QualifyStep::BindPattern(pats));
            }
            if let Some(pat) = node.child_by_field_id(single_pat_field) {
                stack.steps.push(QualifyStep::BindPattern(pat));
            }
        }
    }
    out
}
