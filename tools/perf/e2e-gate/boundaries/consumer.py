# /// script
# requires-python = ">=3.11"
# dependencies = ["tree-sitter==0.27.0", "tree-sitter-rust==0.24.2"]
# ///
"""Check which proposed private paths actually import from a separate Rust crate.

Run uv run consumer.py <product root> [--all-features]. Exit 1 for a confirmed
forbidden import. Build, discovery and probe failures are errors, never evidence
of privacy. This checks named routes, not methods, inferred types or impls.
"""

import argparse
import json
import subprocess
import sys
import tempfile
from collections import defaultdict
from pathlib import Path

import surface


def routes(role, source):
    """Walk modules by their external names, including re-exported modules."""
    definitions, exports, restricted = surface.inventory(source)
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
            allowed = valid and surface.admits(role, key, kind, key in restricted)
            origin = definitions.get(target)
            if kind == "use" and origin is not None:
                allowed &= surface.admits(role, target, origin[0], target in restricted)
            yield "::".join(name), allowed
            if origin and origin[0] == "mod":
                yield from visit(target, name, ancestors | {module}, allowed)

    result = {}
    for path, allowed in visit((), (), set(), True):
        if path in result:
            raise ValueError(f"ambiguous external path: {path}")
        result[path] = allowed
    return result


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


def accessible(root, library, deps, paths):
    """Recompile survivors until rustc positively accepts every reported path."""
    remaining = sorted(paths)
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
                return set(remaining)
            rejected = set()
            for line in run.stderr.splitlines():
                error = json.loads(line)
                if error["level"] != "error" or error["message"].startswith(
                    "aborting due to "
                ):
                    continue
                if (error.get("code") or {}).get("code") != "E0603":
                    raise RuntimeError(error["rendered"])
                spans = [s for s in error["spans"] if s["is_primary"]]
                if not spans or any(
                    s["file_name"] != "<anon>"
                    or not 2 <= s["line_start"] <= len(remaining) + 1
                    for s in spans
                ):
                    raise RuntimeError(error["rendered"])
                rejected.update(s["line_start"] - 2 for s in spans)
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
        candidates = routes(role, root / "crates" / crate / "src")
        actual = accessible(root, artifacts[package], deps, candidates)
        violations = sorted(p for p in actual if not candidates[p])
        print(
            f"{role}\t{crate}\t{len(candidates)}\t{len(actual)}\t{len(violations)}",
            file=sys.stderr,
        )
        for path in violations:
            print(f"{crate}\t{path}")
        failures += len(violations)
    print(
        f"Checked {len(members)} Rust libraries, found {failures} import paths outside their contracts.",
        file=sys.stderr,
    )
    return int(bool(failures))


if __name__ == "__main__":
    sys.exit(main())
