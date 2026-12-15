# /// script
# requires-python = ">=3.11"
# dependencies = ["tree-sitter==0.27.0", "tree-sitter-rust==0.24.2"]
# ///
"""Check which proposed private paths actually import from a separate Rust crate.

Run uv run consumer.py <product root> [--all-features]. Exit 1 for a confirmed
forbidden import or missing publication. Build, discovery and probe failures
are errors, never evidence of privacy. Rust verifies imports. Source
declarations identify operations.
"""

import argparse
import json
import re
import subprocess
import sys
import tempfile
from collections import defaultdict
from functools import partial
from pathlib import Path

import surface


def routes(role, source, *, publications=None):
    """Walk modules by their external names, including re-exported modules."""
    definitions, exports, restricted = surface.inventory(
        source, observe=publications.observe if publications else None
    )
    children = defaultdict(list)
    for key, (kind, public) in definitions.items():
        if public and kind != "macro":
            children[key[:-1]].append((key, kind, key))
    for key, target in exports.items():
        children[key[:-1]].append((key, "use", target))

    def visit(module, external, ancestors, valid):
        if module in ancestors:
            raise ValueError(f"recursive public module alias at {external}")
        for key, kind, target in children[module]:
            name = external + key[-1:]
            allowed = valid and (
                surface.admits_export(role, key, target)
                if kind == "use"
                else surface.admits(role, key, kind, key in restricted)
            )
            origin = definitions.get(target)
            if kind == "use" and origin is not None:
                allowed &= surface.admits(role, target, origin[0], target in restricted)
            if publications and allowed and origin is not None:
                publications.origins["::".join(name)] = (target, origin[0])
            yield "::".join(name), allowed
            if origin and origin[0] == "mod":
                yield from visit(target, name, ancestors | {module}, allowed)

    result = {}
    for path, allowed in visit((), (), set(), True):
        if path in result:
            raise ValueError(f"ambiguous external path: {path}")
        result[path] = allowed
    return result


def factory_result(role, result):
    """Allow opaque contracts or the provider registrar’s associated result."""
    if result is None:
        return False
    if result.type == "generic_type":
        outer = result.child_by_field_name("type").text.split(b"::")[-1]
        if outer == b"Result":
            args = result.child_by_field_name("type_arguments")
            types = [child for child, _ in surface.items(args)]
            result = types[0]
            if (
                role == "language"
                and result.type == "scoped_type_identifier"
                and result.text.endswith(b"::Registered")
                and len(types) == 2
                and types[1].text.split(b"::")[-1] == b"FixedNamesError"
            ):
                return True
    while result.type == "bounded_type":
        result = result.named_children[0]
    return result.type == "abstract_type"


def cli_runner(result):
    """Check the single-run CLI returned by the public constructor."""
    if result is None or result.type != "abstract_type":
        return False
    signature = result.child_by_field_name("trait")
    if signature.type != "function_type":
        return False
    contract = signature.child_by_field_name("trait")
    parameters = signature.child_by_field_name("parameters")
    output = signature.child_by_field_name("return_type")
    inputs = [item.text.split(b"::")[-1] for item, _ in surface.items(parameters)]
    return (
        contract is not None
        and contract.text.split(b"::")[-1] == b"FnOnce"
        and inputs == [b"CommandLine"]
        and output is not None
        and output.text.split(b"::")[-1] == b"ExitCode"
    )


class Publications:
    """Join required caller roles to admitted, rustc-confirmed external names."""

    def __init__(self):
        self.origins = {}
        self.methods = defaultdict(set)
        self.factory_return = None

    def observe(self, module, node):
        if (
            node.type == "function_item"
            and module == ("factory",)
            and surface.name(node) == "new"
        ):
            self.factory_return = node.child_by_field_name("return_type")
            return
        if node.type == "trait_item":
            owner = module + (surface.name(node),)
        elif node.type == "impl_item" and not node.child_by_field_name("trait"):
            ty = node.child_by_field_name("type")
            if ty.type == "generic_type":
                ty = ty.child_by_field_name("type")
            if ty.type != "type_identifier":
                return
            owner = module + (ty.text.decode(),)
        else:
            return
        for method, _ in surface.items(node.child_by_field_name("body")):
            if method.type not in {"function_item", "function_signature_item"}:
                continue
            if node.type == "impl_item" and method.named_children[0].text != b"pub":
                continue
            params = method.child_by_field_name("parameters")
            receiver = any(
                arg.type == "self_parameter" for arg in params.named_children
            )
            self.methods[owner].add((surface.name(method), receiver))

    def missing(self, role, source, actual):
        public = {self.origins[path] for path in actual if path in self.origins}

        def owns(directory, module):
            return (directory / f"{module}.rs").is_file() or (
                directory / module / "mod.rs"
            ).is_file()

        def published(module, kind):
            return {key for key, k in public if k == kind and key[:-1] == module}

        def has_operation(owner):
            return any(receiver for _, receiver in self.methods[owner])

        def contract(module):
            return any(has_operation(key) for key in published(module, "trait"))

        # Require the externally callable path, even if a private alias exists.
        if (
            not (source / "factory.rs").is_file()
            or "factory" not in actual
            or "factory::new" not in actual
            or ("factory", "new") not in published(("factory",), "fn")
        ):
            yield "public factory::new in src/factory.rs"
        elif not factory_result(role, self.factory_return):
            yield "contract return type for factory::new"
        if role == "domain":
            concepts = {
                key[0] for key, kind in public if kind == "mod" and len(key) == 1
            }
            # Private concepts can implement helpers without publishing a contract.
            behavioral = {
                name
                for name in concepts
                if any(owns(source / name, part) for part in ("service", "interface"))
            }
            for name in sorted(behavioral):
                if not contract((name, "interface")):
                    yield f"callable immediate concept interface for {name}"
            if not behavioral and not any(
                published((name, part), "type")
                for name in concepts
                for part in ("types", "errors", "schema")
            ):
                yield "public concept data or callable interface"
        elif role == "workflow":
            # Discover owned use cases even when a parent module was made private.
            cases = source / "inbound/use_cases"
            owned = {case.name for case in cases.glob("*") if owns(case, "interface")}
            if not owned:
                yield "callable inbound use case"
            for name in sorted(owned):
                base = ("inbound", "use_cases", name)
                if not contract(base + ("interface",)):
                    yield f"callable inbound interface for {name}"
                for part in ("types", "errors"):
                    if not published(base + (part,), "type"):
                        yield f"public {part} for {name}"
        elif role == "cli":
            fns = published(("resources",), "fn")
            if ("resources", "command") not in fns:
                yield "public command tree function"
            if ("resources", "CommandLine") not in published(
                ("resources",), "type"
            ) or not cli_runner(self.factory_return):
                yield "public command runner"
        elif role == "sdk":
            entries = sorted(
                directory
                for directory in source.glob("resources/*/*")
                if owns(directory, "entry")
            )
            if not entries:
                yield "callable SDK entry"
            for directory in entries:
                verb = directory.relative_to(source).parts
                _, resource, operation = verb
                stem = "".join(word.capitalize() for word in operation.split("_"))
                port = stem + "EntryServicePort"
                owner = verb + ("interface", port)
                # Follow the exported trait to this exact entry, even if a
                # sibling offers an identically named operation.
                path = f"{resource}::{port}"
                if (
                    path not in actual
                    or self.origins.get(path) != (owner, "trait")
                    or (operation, True) not in self.methods[owner]
                ):
                    yield f"callable resource entry for {'::'.join(verb[1:])}"


def libraries(root, packages):
    """Discover caller-visible libraries from Cargo and roles independently."""
    roles = surface.placements(root / "crates")
    found = {}
    for package in packages:
        manifest = Path(package["manifest_path"])
        if not manifest.is_relative_to(root / "crates"):
            continue
        targets = [t for t in package["targets"] if "lib" in t["kind"]]
        if not targets:
            continue
        if (
            len(targets) != 1
            or Path(targets[0]["src_path"]) != manifest.parent / "src/lib.rs"
        ):
            raise ValueError(f"unsupported library layout: {manifest}")
        crate = manifest.parent.relative_to(root / "crates").as_posix()
        if crate not in roles:
            raise ValueError(f"library has no architecture role: {crate}")
        found[package["id"]] = (crate, roles[crate])
    if not found or set(roles) != {row[0] for row in found.values()}:
        raise ValueError(
            f"crate placements and libraries disagree: {roles.keys() - {v[0] for v in found.values()}}"
        )
    return found


def build(root, members, all_features):
    command = ["cargo", "check", "--locked", "--lib", "--message-format=json"]
    if all_features:
        command.append("--all-features")
    for package in members:
        command.extend(["--package", package])
    run = subprocess.run(
        command, cwd=root, text=True, check=False, stdout=subprocess.PIPE
    )
    artifacts = {}
    deps = set()
    for line in run.stdout.splitlines():
        row = json.loads(line)
        if row["reason"] == "compiler-message":
            print(row["message"]["rendered"], file=sys.stderr)
        if row["reason"] != "compiler-artifact":
            continue
        for file in map(Path, row["filenames"]):
            if file.suffix in {".rmeta", ".rlib", ".so", ".dll", ".dylib"}:
                deps.add(file.parent)
            if (
                row["package_id"] in members
                and "lib" in row["target"]["kind"]
                and file.suffix == ".rmeta"
            ):
                artifacts[row["package_id"]] = file
    run.check_returncode()
    if members.keys() != artifacts.keys():
        raise ValueError(
            f"missing library metadata: {members.keys() - artifacts.keys()}"
        )
    return artifacts, sorted(deps)


def feature_gate(error):
    """Require rustc to highlight a feature predicate on a configured-out item."""
    for note in error["children"]:
        if (
            note["level"] != "note"
            or note["message"] != "found an item that was configured out"
        ):
            continue
        for span in note["spans"]:
            if span["is_primary"] or span["file_name"] == "<anon>":
                continue
            # Repeated diagnostics can omit per-line highlighting in multiline spans.
            lines = [row["text"] for row in span["text"]]
            if not lines:
                continue
            lines[-1] = lines[-1][: span["column_end"] - 1]
            lines[0] = lines[0][span["column_start"] - 1 :]
            predicate = "\n".join(lines)
            if re.search(r'\bfeature\s*=\s*"[^"]+"', predicate):
                return True
    return False


def enabled_library(root, package, member):
    """Build the same Cargo library with all features for a positive control."""
    artifacts, deps = build(root, {package: member}, True)
    return artifacts[package], deps


def accessible(root, library, deps, paths, *, enable=None):
    """Recompile survivors until rustc positively accepts every reported path."""
    remaining = sorted(paths)
    gated = set()
    with tempfile.TemporaryDirectory() as scratch:
        command = [
            "rustc",
            "--edition=2024",
            "--crate-type=lib",
            "--crate-name=external_consumer",
            "--emit=metadata",
            "--error-format=json",
            "--extern",
            f"subject={library}",
            *(f"-Ldependency={dep}" for dep in deps),
            "--out-dir",
            scratch,
            "-",
        ]
        while True:
            code = "extern crate subject;\n" + "".join(
                f"use subject::{path} as _;\n" for path in remaining
            )
            run = subprocess.run(
                command,
                cwd=root,
                input=code,
                text=True,
                check=False,
                capture_output=True,
            )
            if run.returncode == 0:
                if gated:
                    enabled, search = enable()
                    confirmed = accessible(root, enabled, search, gated)
                    if missing := gated - confirmed:
                        raise RuntimeError(
                            f"not public with features enabled: {sorted(missing)}"
                        )
                return set(remaining)
            rejected = set()
            for line in run.stderr.splitlines():
                error = json.loads(line)
                if error["level"] != "error" or error["message"].startswith(
                    "aborting due to "
                ):
                    continue
                reason = (error.get("code") or {}).get("code")
                if reason != "E0603" and not (
                    reason in {"E0432", "E0433"}
                    and enable is not None
                    and feature_gate(error)
                ):
                    raise RuntimeError(error["rendered"])
                spans = [s for s in error["spans"] if s["is_primary"]]
                if not spans or any(
                    s["file_name"] != "<anon>"
                    or not 2 <= s["line_start"] <= len(remaining) + 1
                    for s in spans
                ):
                    raise RuntimeError(error["rendered"])
                for span in spans:
                    index = span["line_start"] - 2
                    if reason != "E0603":
                        gated.add(remaining[index])
                    rejected.add(index)
            if not rejected:
                raise RuntimeError(run.stderr)
            remaining = [p for i, p in enumerate(remaining) if i not in rejected]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--all-features", action="store_true")
    args = parser.parse_args()
    root = args.root.resolve()
    metadata = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--no-deps", "--locked", "--format-version=1"],
            cwd=root,
        )
    )
    members = libraries(root, metadata["packages"])
    artifacts, deps = build(root, members, args.all_features)
    failures = 0
    for package, (crate, role) in sorted(members.items()):
        source = root / "crates" / crate / "src"
        publications = Publications()
        candidates = routes(role, source, publications=publications)
        enable = (
            None
            if args.all_features
            else partial(enabled_library, root, package, members[package])
        )
        actual = accessible(root, artifacts[package], deps, candidates, enable=enable)
        violations = sorted(p for p in actual if not candidates[p])
        missing = list(publications.missing(role, source, actual))
        print(
            f"{role}\t{crate}\t{len(candidates)}\t{len(actual)}\t{len(violations)}\t{len(missing)}",
            file=sys.stderr,
        )
        for path in violations:
            print(f"{crate}\t{path}")
        for obligation in missing:
            print(f"{crate}\tmissing {obligation}")
        failures += len(violations) + len(missing)
    print(
        f"Checked {len(members)} Rust libraries, found {failures} public contract violations.",
        file=sys.stderr,
    )
    return int(bool(failures))


if __name__ == "__main__":
    sys.exit(main())
