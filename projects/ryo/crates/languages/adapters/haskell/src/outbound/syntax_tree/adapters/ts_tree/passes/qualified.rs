//! Lazy per-file Haskell import-resolution table for `SyntaxProperty::QualifiedName`.

use super::super::constants::{PRELUDE_EXPORTS, PRELUDE_MODULE};
use super::super::schemas;
use super::super::types::{GrammarTables, QualifiedText, SourceText, SpanKey};
use crate::domain::labels::types::Field;
use ryo_language::Flag;
use std::collections::{HashMap, HashSet};
use tree_sitter::{Node as TsNode, Tree};

/// Parsed module import directives and implicit `Prelude` state.
struct ImportEnv {
    /// Whether `Prelude` is implicitly imported (lowered by `NoImplicitPrelude` or explicit `import Prelude`).
    implicit_prelude: Flag,
    /// Names explicitly hidden from `Prelude` via `import Prelude hiding (...)`.
    prelude_hidden: HashSet<Box<str>>,
    /// Map from module alias (or full module name) to canonical imported module name.
    module_aliases: HashMap<Box<str>, Box<str>>,
    /// Map from unqualified symbol name to canonical `Module.symbol` when explicitly imported.
    explicit_imports: HashMap<Box<str>, Box<str>>,
    /// Top-level locally declared names in this module (shadow Prelude/imports).
    local_top_decls: HashSet<Box<str>>,
}

/// Check whether any `LANGUAGE` pragma disables `ImplicitPrelude`.
fn has_no_implicit_prelude(root: TsNode<'_>, source: SourceText<'_>) -> Flag {
    let mut cursor = root.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if child.kind() == "pragma" {
                let text = schemas::node_text(child, source);
                if text.contains("NoImplicitPrelude") {
                    return Flag::Raised;
                }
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
        drop(env.module_aliases.insert(alias_name.into(), mod_name.into()));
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
        for item in items {
            let full = format!("{mod_name}.{item}");
            drop(env.explicit_imports.insert(item.into(), full.into_boxed_str()));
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
        prelude_hidden: HashSet::new(),
        module_aliases: HashMap::new(),
        explicit_imports: HashMap::new(),
        local_top_decls: HashSet::new(),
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
    decls: &mut HashSet<Box<str>>,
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

/// Collect pattern-bound variable names introduced by `pattern_node` into `bound`.
fn collect_pattern_vars(pattern_node: TsNode<'_>, source: SourceText<'_>, bound: &mut Vec<Box<str>>) {
    let mut stack = vec![pattern_node];
    while let Some(node) = stack.pop() {
        if node.kind() == "variable" {
            let text = schemas::node_text(node, source);
            if !text.is_empty() {
                bound.push(text.into());
            }
            continue;
        }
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
}

/// Resolve scope-aware `SyntaxProperty::QualifiedName` for identifiers and qualified names.
pub(in super::super) fn collect_qualified_names(
    tree: &Tree,
    source: SourceText<'_>,
    tables: &GrammarTables,
) -> HashMap<SpanKey, QualifiedText> {
    let root = tree.root_node();
    let env = parse_imports(root, source, tables);
    let prelude_set: HashSet<&str> = PRELUDE_EXPORTS.iter().copied().collect();
    let mut out = HashMap::new();
    let mut local_scopes: Vec<Vec<Box<str>>> = Vec::new();
    walk_qualify(
        root,
        source,
        tables,
        &env,
        &prelude_set,
        &mut local_scopes,
        &mut out,
    );
    out
}

/// Check whether `name` is currently shadowed by any active local scope or top-level declaration.
fn is_locally_bound(name: &str, env: &ImportEnv, scopes: &[Vec<Box<str>>]) -> Flag {
    if env.local_top_decls.contains(name) {
        return Flag::Raised;
    }
    for frame in scopes.iter().rev() {
        if frame.iter().any(|item| item.as_ref() == name) {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Recursively resolve qualified and unqualified symbol names in lexical scope.
fn walk_qualify(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GrammarTables,
    env: &ImportEnv,
    prelude_set: &HashSet<&str>,
    scopes: &mut Vec<Vec<Box<str>>>,
    out: &mut HashMap<SpanKey, QualifiedText>,
) {
    let kind = node.kind();
    let span = SpanKey::from(schemas::node_span(node, schemas::to_offset(source.0.len())));

    if kind == "qualified" {
        let mod_field = schemas::ts_field_id_for(tables, Field::Module);
        let id_field = schemas::ts_field_id_for(tables, Field::Id);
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
            let resolved = format!("{canonical_mod}.{id_text}");
            drop(out.insert(span, QualifiedText(resolved.into_boxed_str())));
        }
        return;
    }

    if matches!(
        kind,
        "variable" | "constructor" | "operator" | "constructor_operator"
    ) {
        let text = schemas::node_text(node, source);
        if is_locally_bound(text, env, scopes) == Flag::Lowered {
            if let Some(explicit) = env.explicit_imports.get(text) {
                drop(out.insert(span, QualifiedText(explicit.clone())));
            } else if env.implicit_prelude == Flag::Raised
                && prelude_set.contains(text)
                && !env.prelude_hidden.contains(text)
            {
                let resolved = format!("{PRELUDE_MODULE}.{text}");
                drop(out.insert(span, QualifiedText(resolved.into_boxed_str())));
            } else {
                // Unresolved or hidden unqualified identifier.
            }
        }
        return;
    }

    let introduces_scope = matches!(
        kind,
        "function" | "lambda" | "alternative" | "let_in" | "do" | "list_comprehension"
    );
    if introduces_scope {
        let mut frame = Vec::new();
        let pat_list_field = schemas::ts_field_id_for(tables, Field::Patterns);
        let single_pat_field = schemas::ts_field_id_for(tables, Field::Pattern);
        if let Some(pats) = node.child_by_field_id(pat_list_field) {
            collect_pattern_vars(pats, source, &mut frame);
        }
        if let Some(pat) = node.child_by_field_id(single_pat_field) {
            collect_pattern_vars(pat, source, &mut frame);
        }
        scopes.push(frame);
    }

    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if schemas::is_ast(tables, child.kind_id()) == Flag::Raised {
                walk_qualify(child, source, tables, env, prelude_set, scopes, out);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }

    if introduces_scope {
        drop(scopes.pop());
    }
}
