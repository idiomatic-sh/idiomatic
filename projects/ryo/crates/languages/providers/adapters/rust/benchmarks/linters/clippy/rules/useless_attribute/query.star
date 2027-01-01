LINT_LEVEL_RE = r"^(allow|warn|deny|expect|forbid)$"
USE_LINTS_RE = r"^(rustdoc|ambiguous_glob_reexports|dead_code|deprecated|deprecated_in_future|exported_private_dependencies|hidden_glob_reexports|unreachable_pub|unused|unused_braces|unused_import_braces|unused_imports|redundant_imports|wildcard_imports|enum_glob_use|redundant_pub_crate|macro_use_imports|unsafe_removed_from_name|module_name_repetitions|single_component_path_imports|disallowed_types|unused_trait_names)$"

def lint_level_meta():
    return child("token-tree-meta").has(
        child("path").has(child("path-segment").has(child("name-ref").has(child("ident", matches = LINT_LEVEL_RE)))),
    )

def use_lint_meta():
    return child("token-tree-meta").has(
        child("path").has(child("path-segment").has(child("name-ref").has(child("ident", matches = LINT_LEVEL_RE)))),
        child("token-tree").has(child("ident", matches = USE_LINTS_RE)),
    )

def arm0():
    n = child("attr")
    return select.ast("use").has(
        n.has(lint_level_meta()).no(child("token-tree-meta").has(child("token-tree").has(child("ident", matches = USE_LINTS_RE)))),
    ).emit(n)

def unless_arm0():
    prev_good = child("attr").has(use_lint_meta()).first()
    n = child("attr")
    return select.ast("use").has(
        prev_good,
        n,
        n.start.is_(gt(prev_good.start)),
    ).emit(n)

def arm1():
    n = child("attr")
    return select.ast("extern-crate").has(
        n.has(lint_level_meta()).no(contains("ident", text = "unused_extern_crates")),
    ).no(
        child("attr").has(child("path-meta").has(child("path").has(child("path-segment").has(child("name-ref", text = "macro_use"))).no(child("path")))),
    ).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    unless = unless_arm0(),
    suppress = suppress_scoped("clippy::useless_attribute,clippy::correctness,clippy::all"),
)
