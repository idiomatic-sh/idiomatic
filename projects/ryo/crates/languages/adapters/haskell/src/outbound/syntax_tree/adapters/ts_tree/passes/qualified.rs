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

/// Whether a pragma mentions `NoImplicitPrelude`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PragmaDirective {
    /// Mentions `NoImplicitPrelude`.
    NoImplicitPrelude,
    /// Other pragma.
    Other,
}

/// Test whether a pragma text disables `ImplicitPrelude`.
fn classify_pragma(text: &str) -> PragmaDirective {
    if text.contains("NoImplicitPrelude") {
        PragmaDirective::NoImplicitPrelude
    } else {
        PragmaDirective::Other
    }
}

/// Check whether any `LANGUAGE` pragma disables `ImplicitPrelude`.
fn has_no_implicit_prelude(root: TsNode<'_>, source: SourceText<'_>) -> Flag {
    let mut cursor = root.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if child.kind() == "pragma"
                && classify_pragma(schemas::node_text(child, source))
                    == PragmaDirective::NoImplicitPrelude
            {
                return Flag::Raised;
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    Flag::Lowered
}

/// Extract an operator or variable name from a parenthesized `prefix_id` child.
fn extract_prefix_id_name<'ast>(child: TsNode<'ast>, source: SourceText<'ast>) -> &'ast str {
    let mut inner = child.walk();
    if !inner.goto_first_child() {
        return "";
    }
    loop {
        let sub = inner.node();
        if matches!(sub.kind(), "operator" | "constructor_operator" | "variable") {
            return schemas::node_text(sub, source);
        }
        if !inner.goto_next_sibling() {
            break;
        }
    }
    ""
}

/// Extract the unquoted identifier name from an `import_name` node.
fn extract_import_item_name<'ast>(item: TsNode<'ast>, source: SourceText<'ast>) -> &'ast str {
    let mut cursor = item.walk();
    if !cursor.goto_first_child() {
        return "";
    }
    loop {
        let child = cursor.node();
        if matches!(
            child.kind(),
            "variable" | "constructor" | "operator" | "constructor_operator" | "name"
        ) {
            return schemas::node_text(child, source);
        }
        if child.kind() == "prefix_id" {
            let name = extract_prefix_id_name(child, source);
            if !name.is_empty() {
                return name;
            }
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
    ""
}

/// Check whether an `import` node contains an unnamed keyword token matching `keyword`.
fn import_has_keyword(import_node: TsNode<'_>, source: SourceText<'_>, keyword: &str) -> Flag {
    let mut cursor = import_node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if !child.is_named() && schemas::node_text(child, source) == keyword {
                return Flag::Raised;
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    Flag::Lowered
}

/// Record one `import` declaration into `env`.
fn record_import_decl(
    imp: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GrammarTables,
    env: &mut ImportEnv,
) {
    let mod_field = schemas::ts_field_id_for(tables, Field::Module);
    let alias_field = schemas::ts_field_id_for(tables, Field::Alias);
    let names_field = schemas::ts_field_id_for(tables, Field::Names);
    if imp.kind() != "import" {
        return;
    }
    let Some(mod_node) = imp.child_by_field_id(mod_field) else {
        return;
    };
    let mod_name = schemas::node_text(mod_node, source).trim_end_matches('.');
    let qualified = import_has_keyword(imp, source, "qualified");
    let hiding = import_has_keyword(imp, source, "hiding");
    if let Some(alias_node) = imp.child_by_field_id(alias_field) {
        let alias_name = schemas::node_text(alias_node, source).trim_end_matches('.');
        drop(
            env.module_aliases
                .insert(alias_name.into(), mod_name.into()),
        );
    } else {
        drop(env.module_aliases.insert(mod_name.into(), mod_name.into()));
    }
    let list_node = imp.child_by_field_id(names_field);
    if mod_name == PRELUDE_MODULE {
        if hiding == Flag::Raised {
            if let Some(list) = list_node {
                let mut items = Vec::new();
                collect_import_list_names(list, source, &mut items);
                for item in items {
                    env.prelude_hidden.extend([Box::from(item)]);
                }
            }
        } else if qualified == Flag::Raised || list_node.is_some() {
            env.implicit_prelude = Flag::Lowered;
        } else {
            // Plain `import Prelude` keeps implicit Prelude active.
        }
    }
    if qualified == Flag::Lowered
        && hiding == Flag::Lowered
        && let Some(list) = list_node
    {
        let mut items = Vec::new();
        collect_import_list_names(list, source, &mut items);
        let mut full_buf = String::with_capacity(mod_name.len().saturating_add(16_usize));
        for item in items {
            full_buf.clear();
            full_buf.push_str(mod_name);
            full_buf.push('.');
            full_buf.push_str(item);
            drop(
                env.explicit_imports
                    .insert(item.into(), full_buf.as_str().into()),
            );
        }
    }
}

/// Collect import aliases, explicit imports, and `Prelude` hiding rules from `imports`.
fn parse_imports(root: TsNode<'_>, source: SourceText<'_>, tables: &GrammarTables) -> ImportEnv {
    let mut env = ImportEnv {
        implicit_prelude: if has_no_implicit_prelude(root, source) == Flag::Raised {
            Flag::Lowered
        } else {
            Flag::Raised
        },
        prelude_hidden: FxHashSet::with_hasher(FxBuildHasher),
        module_aliases: FxHashMap::with_hasher(FxBuildHasher),
        explicit_imports: FxHashMap::with_hasher(FxBuildHasher),
        local_top_decls: FxHashSet::with_hasher(FxBuildHasher),
    };

    let imports_field = schemas::ts_field_id_for(tables, Field::Imports);
    if let Some(imports_node) = root.child_by_field_id(imports_field) {
        let mut cursor = imports_node.walk();
        if cursor.goto_first_child() {
            loop {
                record_import_decl(cursor.node(), source, tables, &mut env);
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
    }

    collect_top_level_decls(root, source, tables, &mut env.local_top_decls);
    env
}

/// Collect every symbol name listed inside an `import_list` node into `out`.
fn collect_import_list_names<'ast>(
    list_node: TsNode<'ast>,
    source: SourceText<'ast>,
    out: &mut Vec<&'ast str>,
) {
    let mut cursor = list_node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if child.kind() == "import_name" {
                let name = extract_import_item_name(child, source);
                if !name.is_empty() {
                    out.push(name);
                }
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
}

/// Record top-level value bindings declared in the current module.
fn collect_top_level_decls(
    root: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GrammarTables,
    decls: &mut FxHashSet<Box<str>>,
) {
    let decls_field = schemas::ts_field_id_for(tables, Field::Declarations);
    let name_field = schemas::ts_field_id_for(tables, Field::Name);
    let Some(decls_node) = root.child_by_field_id(decls_field) else {
        return;
    };
    let mut cursor = decls_node.walk();
    if cursor.goto_first_child() {
        loop {
            let decl = cursor.node();
            if matches!(decl.kind(), "function" | "bind")
                && let Some(name_node) = decl.child_by_field_id(name_field)
            {
                let text = schemas::node_text(name_node, source);
                if !text.is_empty() {
                    decls.extend([Box::from(text)]);
                }
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
}

/// Push all direct children of `node` onto `stack`.
fn push_all_children<'a>(node: TsNode<'a>, stack: &mut Vec<TsNode<'a>>) {
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            stack.push(cursor.node());
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
}

/// Collect pattern-bound variable names introduced by `pattern_node` into `scopes`.
fn collect_pattern_vars(
    pattern_node: TsNode<'_>,
    source: SourceText<'_>,
    scopes: &mut LocalScopes,
) {
    let mut stack = vec![pattern_node];
    while let Some(node) = stack.pop() {
        if node.kind() == "variable" {
            let text = schemas::node_text(node, source);
            if !text.is_empty() {
                scopes.bind(text);
            }
            continue;
        }
        push_all_children(node, &mut stack);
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

/// Resolution result for an unqualified Haskell identifier.
enum ResolvedName {
    /// Resolved canonical `Module.symbol` name.
    Found(QualifiedText),
    /// Unresolved, locally shadowed, or hidden identifier.
    None,
}

/// Resolve an unqualified identifier against explicit imports and implicit `Prelude`.
fn resolve_unqualified(
    text: &str,
    env: &ImportEnv,
    prelude_set: &FxHashSet<&str>,
    qual_buf: &mut String,
) -> ResolvedName {
    if let Some(explicit) = env.explicit_imports.get(text) {
        return ResolvedName::Found(QualifiedText(explicit.as_ref().into()));
    }
    if env.implicit_prelude == Flag::Raised
        && prelude_set.contains(text)
        && !env.prelude_hidden.contains(text)
    {
        qual_buf.clear();
        qual_buf.push_str(PRELUDE_MODULE);
        qual_buf.push('.');
        qual_buf.push_str(text);
        return ResolvedName::Found(QualifiedText(qual_buf.as_str().into()));
    }
    ResolvedName::None
}

/// One pending work item for iterative scope-aware Haskell name qualification.
enum QualifyStep<'a> {
    /// Visit a Haskell AST node.
    Visit(TsNode<'a>),
    /// Pop the innermost local-binding scope frame after leaving its subtree.
    PopScope,
}

/// Push AST children of `node` onto `stack` in reverse grammar order.
fn push_qualify_children<'a>(
    node: TsNode<'a>,
    tables: &GrammarTables,
    stack: &mut Vec<QualifyStep<'a>>,
) {
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        let base = stack.len();
        loop {
            let child = cursor.node();
            if schemas::is_ast(tables, child.kind_id()) == Flag::Raised {
                stack.push(QualifyStep::Visit(child));
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
        if let Some(pushed) = stack.get_mut(base..) {
            pushed.reverse();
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
    let env = parse_imports(root, source, tables);
    let prelude_set: FxHashSet<&str> = PRELUDE_EXPORTS.iter().copied().collect();
    let mut out = FxHashMap::with_hasher(FxBuildHasher);
    let mut scopes = LocalScopes::empty();
    let mod_field = schemas::ts_field_id_for(tables, Field::Module);
    let id_field = schemas::ts_field_id_for(tables, Field::Id);
    let pat_list_field = schemas::ts_field_id_for(tables, Field::Patterns);
    let single_pat_field = schemas::ts_field_id_for(tables, Field::Pattern);
    let source_len = schemas::to_offset(source.0.len());
    let root_id = RootNodeId(root.id());
    let mut qual_buf = String::with_capacity(64_usize);
    let mut stack = vec![QualifyStep::Visit(root)];

    while let Some(step) = stack.pop() {
        let node = match step {
            QualifyStep::PopScope => {
                scopes.pop_scope();
                continue;
            }
            QualifyStep::Visit(node) => node,
        };
        let kind = node.kind();
        let span = SpanKey::from(schemas::node_span(node, root_id, source_len));

        if kind == "qualified" {
            if let (Some(mod_node), Some(id_node)) = (
                node.child_by_field_id(mod_field),
                node.child_by_field_id(id_field),
            ) {
                let mod_text = schemas::node_text(mod_node, source).trim_end_matches('.');
                let id_text = schemas::node_text(id_node, source);
                let canonical_mod = env
                    .module_aliases
                    .get(mod_text)
                    .map_or(mod_text, Box::as_ref);
                qual_buf.clear();
                qual_buf.push_str(canonical_mod);
                qual_buf.push('.');
                qual_buf.push_str(id_text);
                drop(out.insert(span, QualifiedText(qual_buf.as_str().into())));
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
                    resolve_unqualified(text, &env, &prelude_set, &mut qual_buf)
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
            if let Some(pats) = node.child_by_field_id(pat_list_field) {
                collect_pattern_vars(pats, source, &mut scopes);
            }
            if let Some(pat) = node.child_by_field_id(single_pat_field) {
                collect_pattern_vars(pat, source, &mut scopes);
            }
            stack.push(QualifyStep::PopScope);
        }

        push_qualify_children(node, tables, &mut stack);
    }
    out
}
