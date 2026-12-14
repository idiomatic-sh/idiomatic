# /// script
# requires-python = ">=3.11"
# dependencies = ["tree-sitter==0.27.0", "tree-sitter-rust==0.24.2"]
# ///
"""Inventory explicit library exports from the Ryo source snapshot.

Run uv run surface.py projects/ryo/crates > inventory.tsv
Pass a second path argument for a TSV of individual declarations and aliases.
The first seven columns after crate count currently visible declarations and
reexport bindings. The next seven count those losing all existing public routes
under admits(). This models paths before relocation, not a deletion forecast.

Count free functions, not methods. Types include aliases, structs, unions and enums.
Count traits and constants/statics separately. Each pub use binding is a distinct
name in its declaring module, even if it forwards to an already counted definition.
No expansion of macros, derives or generated code. Exported macros are separate.
Only the cfg exclusions in items(), the local use syntax and the single-level
local globs present here are modeled. External forwards count as bindings only.
"""

import re
import sys
from collections import Counter
from pathlib import Path

import tomllib
import tree_sitter_rust
from tree_sitter import Language, Parser

PARSER = Parser(Language(tree_sitter_rust.language()))
KINDS = {
    "struct_item": "type",
    "enum_item": "type",
    "union_item": "type",
    "type_item": "type",
    "trait_item": "trait",
    "function_item": "fn",
    "mod_item": "mod",
    "static_item": "value",
    "const_item": "value",
}


def name(node):
    return node.child_by_field_name("name").text.decode()


def leaves(node, base=()):
    if node.type == "scoped_use_list":
        path = node.child_by_field_name("path")
        yield from leaves(
            node.child_by_field_name("list"),
            base + tuple(path.text.decode().split("::")),
        )
    elif node.type == "use_list":
        for child in node.named_children:
            if child.type not in ("line_comment", "block_comment"):
                yield from leaves(child, base)
    else:
        alias = node.child_by_field_name("alias")
        target = node.child_by_field_name("path") if alias else node
        path = base + tuple(target.text.decode().split("::"))
        if path[-1] == "self":
            path = path[:-1]
        yield path, alias.text.decode() if alias else path[-1]


def items(body):
    attrs = []
    for node in body.named_children:
        if node.type == "attribute_item":
            attrs.append("".join(node.text.decode().split()))
        elif node.type not in ("line_comment", "block_comment"):
            if not any(
                re.fullmatch(
                    r"#\[cfg\((?:test|any\(test,?\)|all\((?:(?:[^()]|\([^()]*\))*,)?test(?:,.*)?\))\)\]",
                    attr,
                )
                for attr in attrs
            ):
                yield node, attrs
            attrs = []


def opaque_return_error(node):
    """Recognize an error immediately following an impl Trait return bound."""
    bound = node.prev_sibling
    if bound is None:
        return False
    result = bound
    while result.parent is not None and result.parent.type == "bounded_type":
        result = result.parent
    function = result.parent
    while bound.type == "bounded_type":
        bound = bound.named_children[0]
    return (
        bound.type == "abstract_type"
        and function is not None
        and function.type in ("function_item", "function_signature_item")
        and result == function.child_by_field_name("return_type")
    )


def parse_source(path):
    """Keep trait names and byte positions when inventorying opaque returns.

    tree-sitter-rust 0.24.2 rejects a higher-ranked bound after the first
    trait in impl Trait. Only the inventory can omit its lifetime binder.
    Rustc and the rustdoc signature check read the original source.
    """
    source = path.read_bytes()
    root = PARSER.parse(source).root_node
    if not root.has_error:
        return root

    adjusted = bytearray(source)
    pending = [root]
    while pending:
        node = pending.pop()
        if node.is_missing:
            raise ValueError(path)
        if not node.is_error:
            pending.extend(child for child in node.children if child.has_error)
            continue
        children = node.children
        if (
            not opaque_return_error(node)
            or not children
            or len(children) % 3
            or any(child.has_error for child in children)
        ):
            raise ValueError(path)
        for index in range(0, len(children), 3):
            plus, binder, trait = children[index : index + 3]
            if (
                plus.type != "+"
                or binder.type != "for_lifetimes"
                or trait.type
                not in ("generic_type", "identifier", "scoped_type_identifier")
            ):
                raise ValueError(path)
            adjusted[binder.start_byte : binder.end_byte] = re.sub(
                rb"[^\r\n]", b" ", binder.text
            )

    root = PARSER.parse(bytes(adjusted)).root_node
    if root.has_error:
        raise ValueError(path)
    return root


def inventory(root, *, observe=None):
    definitions = {}
    exports = {}
    globs = []
    restricted = set()

    def read(path, mod, body=None):
        if body is None:
            body = parse_source(path)
        for node, attrs in items(body):
            if observe is not None:
                observe(mod, node)
            if node.type == "macro_definition" and "#[macro_export]" in attrs:
                definitions[(name(node), "!")] = ("macro", True)
            if node.type not in KINDS and node.type != "use_declaration":
                continue
            public = node.named_children[0].text == b"pub"
            if node.type == "use_declaration":
                if public:
                    for target, alias in leaves(node.child_by_field_name("argument")):
                        if target[0] == "crate":
                            target = target[1:]
                        elif (
                            not target[0].startswith("ryo_")
                            and target[0] != "instrumentation"
                        ):
                            parent = mod
                            while target[0] in ("super", "self"):
                                if target[0] == "super":
                                    parent = parent[:-1]
                                target = target[1:]
                            target = parent + target
                        if alias == "*":
                            globs.append((mod, target[:-1]))
                        else:
                            exports[mod + (alias,)] = target
                continue
            key = mod + (name(node),)
            definitions[key] = (KINDS[node.type], public)
            if node.type in {"type_item", "union_item"} or (
                node.type == "mod_item" and node.child_by_field_name("body") is not None
            ):
                restricted.add(key)
            if node.type == "mod_item":
                inline = node.child_by_field_name("body")
                file = root.joinpath(*key).with_suffix(".rs")
                read(
                    path
                    if inline
                    else file
                    if file.exists()
                    else root.joinpath(*key, "mod.rs"),
                    key,
                    inline,
                )

    read(root / "lib.rs", ())
    for mod, target in globs:
        for key in list(exports):
            if key[:-1] == target:
                exports.setdefault(mod + key[-1:], key)
        for key, (_, public) in definitions.items():
            if key[:-1] == target and public:
                exports[mod + key[-1:]] = key

    def resolve(target):
        seen = set()
        while target in exports:
            if target in seen:
                raise ValueError(f"alias cycle: {target}")
            seen.add(target)
            target = exports[target]
        return target

    return (
        definitions,
        {key: resolve(target) for key, target in exports.items()},
        restricted,
    )


def placements(crates):
    """Resolve the same pinned crate placements as the collection contract gate."""
    # This script also runs directly from the product directory under uv.
    sys.path.insert(0, str(Path(__file__).resolve().parents[4] / "ci/scripts/checks"))
    try:
        from crate_roles import crate_roles
    finally:
        sys.path.pop(0)

    manifest = tomllib.loads((crates.parent / "tastemaker.toml").read_text())
    roles = {}
    for spec in crate_roles(
        manifest["specs"], lambda path: (crates.parent / path).read_text()
    ):
        family = spec["spec"].partition("@")[0]
        role = family.removeprefix("idiomatic.ryo/").removesuffix("-crate")
        if family != f"idiomatic.ryo/{role}-crate" or role not in {
            "domain",
            "domain-adapter",
            "workflow",
            "language",
            "cli",
            "sdk",
        }:
            continue
        excluded = set()
        for pattern in spec.get("exclude", []):
            if not isinstance(pattern, str):
                raise TypeError(f"expected a path exclusion on {role} crate placement")
            excluded.update(crates.parent.glob(re.sub(r"\{[^}]+\}", "*", pattern)))
        for include in spec["include"]:
            pattern = re.sub(r"\{[^}]+\}", "*", include)
            for path in crates.parent.glob(pattern):
                if path in excluded or not excluded.isdisjoint(path.parents):
                    continue
                name = path.relative_to(crates).as_posix()
                if name in roles:
                    raise ValueError(f"ambiguous role for {name}")
                roles[name] = role
    return roles


def admits(role, key, kind, restricted=False):
    """Conservative mask on existing paths. No invented replacements."""
    if kind == "macro":
        return True
    if restricted and kind == "mod" and not (role == "language" and len(key) > 1):
        return False
    if "composition" in key:
        return False
    if key[0] == "factory":
        if len(key) == 1:
            return kind == "mod"
        return key == ("factory", "new") and kind == "fn"
    if role == "sdk":
        if len(key) == 1:
            return kind == "use" or (kind == "mod" and key[0] == "resources")
        if key[0] != "resources":
            return False
        if len(key) > 4:
            # A resource exports its contract and vocabulary, never its entry.
            return len(key) == 5 and (
                (key[3] == "interface" and kind in {"type", "trait"})
                or (key[3] in {"types", "errors"} and kind == "type")
            )
        return kind == "use" or (
            len(key) <= 3
            and kind == "mod"
            and key[-1]
            not in {
                "service",
                "adapters",
                "concepts",
                "application",
                "domain",
                "inbound",
                "outbound",
                "fixtures",
                "macros",
                "types",
                "errors",
                "connections",
            }
        )
    if role == "cli":
        return key[0] == "resources" and (
            (len(key) == 1 and kind == "mod")
            or (len(key) == 2 and kind in {"fn", "type"} and not restricted)
        )
    if kind == "use":
        return False
    if role == "language":
        return key[0] == "settings" and (len(key) > 1 or kind == "mod")
    if role == "workflow":
        if key[0] != "inbound" or (len(key) > 1 and key[1] != "use_cases"):
            return False
        if len(key) <= 3:
            return kind == "mod"
        return key[3] in {"types", "errors", "interface"} and (
            (len(key) == 4 and kind == "mod") or (len(key) == 5 and kind != "mod")
        )
    if len(key) == 1:
        return kind == "mod" and key[0] not in {
            "cases",
            "fixtures",
            "service",
            "adapters",
            "concepts",
            "collections",
            "application",
            "domain",
            "inbound",
            "outbound",
        }
    return key[1] in {"interface", "types", "errors", "schema"} and (
        (len(key) == 2 and kind == "mod") or (len(key) == 3 and kind != "mod")
    )


def admits_export(role, alias, target):
    """SDK facades can forward resource contracts, never a crate factory."""
    if target[0].startswith("ryo_"):
        target = target[1:]
    return target[:1] != ("factory",) and admits(role, alias, "use")


def reachable(definitions, exports):
    modules = {()}
    while True:
        before = len(modules)
        for key, (kind, public) in definitions.items():
            if public and kind == "mod" and key[:-1] in modules:
                modules.add(key)
        for key, target in exports.items():
            if key[:-1] in modules and definitions.get(target, (None,))[0] == "mod":
                modules.add(target)
        if before == len(modules):
            break
    bindings = {k: v for k, v in exports.items() if k[:-1] in modules}
    aliases = set(bindings.values())
    visible = {
        k: v[0]
        for k, v in definitions.items()
        if v[1] and (k[:-1] in modules or k in aliases or v[0] == "macro")
    }
    return visible, bindings


def scan(role, root, details=None, *, crate=None):
    crate = crate or role
    definitions, exports, restricted = inventory(root)
    all_items, bindings = reachable(definitions, exports)
    kept = {
        k: v for k, v in definitions.items() if admits(role, k, v[0], k in restricted)
    }
    kept_items, kept_bindings = reachable(
        kept,
        {
            k: target
            for k, target in exports.items()
            if admits_export(role, k, target)
            and (target not in definitions or target in kept)
        },
    )
    for target in sorted(set(bindings.values()) - all_items.keys()):
        if not target[0].startswith("ryo_") and target[0] != "instrumentation":
            print(crate, "unresolved", "::".join(target), file=sys.stderr)
    if details is not None:
        for k, kind in sorted(all_items.items()):
            details.append(
                (crate, kind, "::".join(k), "", "kept" if k in kept_items else "closed")
            )
        for k, target in sorted(bindings.items()):
            details.append(
                (
                    crate,
                    "use",
                    "::".join(k),
                    "::".join(target),
                    "kept" if k in kept_bindings else "closed",
                )
            )
    counts = Counter(all_items.values())
    dropped = Counter(all_items[k] for k in all_items.keys() - kept_items.keys())
    counts["use"] = len(bindings)
    dropped["use"] = len(bindings) - len(kept_bindings)
    return counts, dropped


if __name__ == "__main__":
    crates = Path(sys.argv[1])
    details = [] if len(sys.argv) > 2 else None
    columns = ["mod", "type", "trait", "fn", "value", "use", "macro"]
    totals = Counter()
    losses = Counter()
    print("crate", *columns, *["-" + k for k in columns], sep="\t")
    roles = placements(crates)
    for path in sorted(crates.rglob("src/lib.rs")):
        if (
            "tests" in path.relative_to(crates).parts
            or not (path.parent.parent / "Cargo.toml").exists()
        ):
            continue
        crate = str(path.parent.parent.relative_to(crates))
        if crate not in roles:
            raise ValueError(f"No crate role for {crate}")
        counts, dropped = scan(roles[crate], path.parent, details, crate=crate)
        print(crate, *[c[k] for c in (counts, dropped) for k in columns], sep="\t")
        totals += counts
        losses += dropped
    print("Total", *[c[k] for c in (totals, losses) for k in columns], sep="\t")

    if details is not None:
        with Path(sys.argv[2]).open("w", encoding="utf-8") as file:
            print(
                "crate",
                "kind",
                "declaration_or_binding",
                "resolved_target",
                "status",
                sep="\t",
                file=file,
            )
            for row in details:
                print(*row, sep="\t", file=file)
