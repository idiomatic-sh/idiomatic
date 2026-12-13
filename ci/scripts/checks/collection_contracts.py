"""Verify typed contracts for all production items selected by Tastemaker."""

import json
import os
import re
import subprocess
from argparse import ArgumentParser
from dataclasses import dataclass
from pathlib import Path

import tomllib

if __package__:
    from .component_replays import packages
    from .component_timings import base_revision
    from .port_contracts import binaries, library_name
else:
    from component_replays import packages
    from component_timings import base_revision
    from port_contracts import binaries, library_name


@dataclass(frozen=True)
class Contract:
    """One member's test, instantiated checker and expected production module."""

    checker: str
    module: str
    shape: str


def path_pattern(pattern):
    """Convert a TM directory capture to one glob segment."""
    if not isinstance(pattern, str):
        raise ValueError(f"expected a directory selector, got {pattern!r}")
    return re.sub(r"\{[\w-]+\}", "*", pattern)


def excluded(path, placement):
    """Anchor excludes at the same spec root as the include."""
    return any(
        (Path("/") / candidate).match(
            Path("/") / path_pattern(pattern).removesuffix("/**")
        )
        for pattern in placement.get("exclude", ())
        for candidate in (path, *path.parents)
    )


def role_patterns(specs, read):
    """Expand only crate-level TM placements, including a pinned historical role."""
    roles = []
    for spec in specs:
        name, _, version = spec["spec"].partition("@")
        if name.startswith("idiomatic.ryo/") and name.endswith("-crate"):
            roles.append((spec, name.split("/")[1], version))
    if not roles:
        return
    lock = tomllib.loads(read(Path("tastemaker.lock")))
    pins = lock.get("packages", {}).get("idiomatic.ryo", {}).get("specs", {})
    for role, name, version in roles:
        pinned = version or pins.get(name)
        if not pinned:
            raise ValueError(f"unpinned crate spec {name}")
        if not isinstance(pinned, str):
            raise TypeError(f"ambiguous crate spec version for {name}")
        path = Path("tastemaker/specs") / name / pinned / "spec.toml"
        nested = tomllib.loads(read(path)).get("specs", [])
        for binding in contract_specs(nested):
            for crate in role["include"]:
                for pattern in binding["include"]:
                    yield (
                        path_pattern(f"{crate}/{pattern}"),
                        role,
                        binding,
                        len(Path(pattern).parts),
                    )


def item_stem(collection, read):
    """Match one direct, non-generic NAME type in the owning Item trait."""
    try:
        source = read(collection / "interface.rs")
    except (FileNotFoundError, subprocess.CalledProcessError) as exc:
        raise ValueError(f"missing collection interface: {collection}") from exc
    # Ignore braces and apparent declarations in comments and string literals.
    source = re.sub(r'//[^\n]*|/\*[\s\S]*?\*/|"(?:\\.|[^"\\])*"', " ", source)
    names = []
    for trait in re.finditer(r"\btrait\s+\w+Item\b[^{;]*\{", source):
        depth = 1
        for token in re.finditer(
            r"[{}]|\bconst\s+NAME\s*:\s*([^;]+);", source[trait.end() :]
        ):
            if token.group() == "{":
                depth += 1
            elif token.group() == "}":
                depth -= 1
                if depth == 0:
                    break
            elif depth == 1:
                names.append(token[1].partition("=")[0].strip())
    if len(names) != 1:
        raise ValueError(f"missing or ambiguous collection identity in {collection}")
    path = names[0]
    given = re.fullmatch(r"(?:\w+::)*([A-Z][a-zA-Z0-9]*)", path)
    alias = re.search(rf"\buse\b[^;]*\bas\s+{re.escape(path)}\b", source)
    if not given or alias or given[1] == "Name":
        raise ValueError(f"unsupported collection identity {path} in {collection}")
    stem = given[1].removesuffix("Name")
    # Keep acronym runs together as in Tastemaker's snake conversion.
    return re.sub(r"(?<=[a-z0-9])(?=[A-Z])|(?<=[A-Z])(?=[A-Z][a-z])", "_", stem).lower()


def checker_params(params, collection, read):
    """Resolve contract names from the production interface or output module."""
    if "{stem}" in params["checker"]:
        values = {"stem": item_stem(collection, read)}
    elif "{output}" in params["checker"]:
        role = collection.parent.name
        values = {
            "output": role,
            "Output": "".join(word.capitalize() for word in role.split("_")),
        }
    else:
        return params
    return {key: value.format(**values) for key, value in params.items()}


def contract_scope(specs, read, discover):
    """Resolve crate placements without using member tests as a registry."""
    result = list(contract_specs(specs))
    for pattern, role, binding, depth in role_patterns(specs, read):
        for collection in discover(pattern):
            crate = collection.parents[depth - 1]
            if excluded(crate, role) or excluded(
                collection.relative_to(crate), binding
            ):
                continue
            result.append(
                {
                    "spec": binding["spec"],
                    "include": [collection.as_posix()],
                    "params": checker_params(binding["params"], collection, read),
                }
            )
    return result


def current_scope(root, specs):
    def discover(pattern):
        for path in root.glob(pattern):
            if path.is_dir():
                yield path.relative_to(root)

    return contract_scope(specs, lambda path: (root / path).read_text(), discover)


def base_scope(root, revision):
    """Read the base manifest and track production files renamed since that commit."""
    commit = subprocess.check_output(
        ["git", "rev-parse", "--verify", "--end-of-options", f"{revision}^{{commit}}"],
        cwd=root,
        text=True,
    ).strip()

    def read(path):
        return subprocess.check_output(
            ["git", "show", f"{commit}:./{path}"], cwd=root, text=True
        )

    tree = subprocess.check_output(
        ["git", "ls-tree", "--name-only", "-drz", commit, "--", "."], cwd=root
    )
    directories = [Path(path) for path in os.fsdecode(tree).split("\0") if path]

    def discover(pattern):
        return (path for path in directories if (root / path).match(root / pattern))

    previous = contract_scope(
        tomllib.loads(read("tastemaker.toml"))["specs"], read, discover
    )
    changes = subprocess.check_output(
        [
            "git",
            "diff",
            "--relative",
            "--name-status",
            "-z",
            "--find-renames",
            "--diff-filter=R",
            commit,
            "--",
        ],
        cwd=root,
    )
    fields = iter(os.fsdecode(changes).split("\0")[:-1])
    renamed = {}
    for _, old, new in zip(fields, fields, fields, strict=True):
        original = root / old
        if original.name in ("item.rs", "adapter.rs") and any(
            original.parent.parent.match(root / pattern)
            for spec in contract_specs(previous)
            for pattern in spec["include"]
        ):
            renamed[original] = root / new
    return previous, renamed


def contract_specs(specs):
    """Select both pinned and unversioned collection specifications."""
    for spec in specs:
        if spec["spec"].split("@")[0] == "idiomatic.ryo/collection-contracts":
            yield spec


def member_files(collection):
    """Use the same production roles for current coverage and the base scope."""
    for role in ("item", "adapter"):
        yield from collection.glob(f"*/{role}.rs")


def placements(root, directories, specs, previous=(), renamed=None):
    """Discover the denominator from production paths, independently of Rust tests."""
    owners = {directory / "src": directory for directory in directories}
    required = {}
    covered = {}
    for spec in current_scope(root, specs):
        checker = spec["params"]["checker"]
        entry = spec["params"]["entry"]
        shape = spec["params"].get("shape")
        if (
            shape not in ("function", "method")
            or not re.fullmatch(r"crate(?:::\w+)+", checker)
            or (shape == "method" and checker.count("::") < 2)
            or not re.fullmatch(r"\w+", entry)
        ):
            raise ValueError(f"invalid collection contract {spec}")
        for pattern in spec["include"]:
            collections = list(root.glob(pattern))
            if not collections:
                raise ValueError(f"unknown collection {pattern}")
            for collection in collections:
                source = next((p for p in collection.parents if p in owners), None)
                if source is None:
                    raise ValueError(
                        f"collection outside a Cargo library: {collection}"
                    )
                members = list(member_files(collection))
                if not members:
                    raise ValueError(f"empty collection {collection}")
                tests = required.setdefault(owners[source], {})
                covered.update(dict.fromkeys(members, spec["params"]))
                for path in members:
                    module = "::".join(path.parent.relative_to(source).parts)
                    test = f"{module}::{path.stem}_test::{entry}"
                    if test in tests:
                        raise ValueError(f"duplicate contract for {test}")
                    tests[test] = Contract(
                        checker.removeprefix("crate::"), f"{module}::{path.stem}", shape
                    )
    # Apply the old patterns to the current sources. A deleted member owes no test.
    dropped = {
        path.relative_to(root)
        for spec in contract_specs(previous)
        for pattern in spec["include"]
        for collection in root.glob(pattern)
        for path in member_files(collection)
        if path not in covered
    }
    for original, destination in (renamed or {}).items():
        if destination not in covered:
            raise ValueError(
                f"uncovered moved contract: {original.relative_to(root)} -> {destination.relative_to(root)}"
            )
    if dropped:
        raise ValueError(
            f"removed collection contracts for {sorted(map(str, dropped))}"
        )
    for spec in contract_specs(previous):
        if "params" not in spec:
            continue
        for pattern in spec["include"]:
            for path, params in covered.items():
                if (
                    path.parent.parent.match(root / pattern)
                    and params != spec["params"]
                ):
                    raise ValueError(f"changed collection contract for {path}")
            for original, destination in (renamed or {}).items():
                if (
                    original.parent.parent.match(root / pattern)
                    and covered[destination] != spec["params"]
                ):
                    raise ValueError(f"changed collection contract for {destination}")
    return required


def production_documents(root, selected):
    """Get private types and expanded trait implementations from the pinned Rust toolchain."""
    nightly = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]["metadata"][
        "api"
    ]["nightly"]
    command = [
        "cargo",
        "+" + nightly,
        "doc",
        "--locked",
        "--lib",
        "--all-features",
        "--no-deps",
        "--document-private-items",
        "-Zunstable-options",
        "--output-format=json",
        "--message-format=json-render-diagnostics",
    ]
    package_ids = {package["id"] for package, _, _ in selected}
    for package, _, _ in selected:
        command.extend(["--package", package["name"]])
    env = os.environ.copy()
    key, separator = (
        ("CARGO_ENCODED_RUSTDOCFLAGS", "\x1f")
        if "CARGO_ENCODED_RUSTDOCFLAGS" in env
        else ("RUSTDOCFLAGS", " ")
    )
    env[key] = separator.join(
        filter(None, [env.get(key), "-Zunstable-options", "--document-hidden-items"])
    )
    output = subprocess.check_output(command, cwd=root, env=env, text=True)
    documents = {}
    for line in output.splitlines():
        row = json.loads(line)
        if row["reason"] != "compiler-artifact" or row["package_id"] not in package_ids:
            continue
        library = library_name(row["target"])
        if not library:
            continue
        for path in map(Path, row["filenames"]):
            if path.suffix != ".json":
                continue
            if path.stem != library or row["package_id"] in documents:
                raise ValueError(f"ambiguous collection rustdoc artifact {path}")
            documents[row["package_id"]] = path
    if documents.keys() != package_ids:
        raise ValueError("missing production documentation for a collection crate")
    return documents


def production_subjects(document, library, expected):
    """Resolve each role to a unique concrete implementation, excluding test doubles."""
    if (
        document["format_version"] != 61
        or not document["includes_private"]
        or document["index"][str(document["root"])]["name"] != library
    ):
        raise ValueError(
            f"{library}: expected private rustdoc format 61 for this crate"
        )
    candidates = {
        f"{library}::{contract.module}": set() for contract in expected.values()
    }
    paths = document["paths"]
    for item in document["index"].values():
        impl = item["inner"].get("impl")
        if (
            not impl
            or not impl["trait"]
            or impl["is_synthetic"]
            or impl["blanket_impl"]
            or impl["is_negative"]
        ):
            continue
        receiver = impl["for"].get("resolved_path")
        if not receiver:
            continue
        path = paths.get(str(receiver["id"]))
        if not path or path["crate_id"] != 0:
            continue
        module = "::".join(path["path"][:-1])
        if module not in candidates:
            continue
        role = path["path"][-2]
        trait = paths[str(impl["trait"]["id"])]["path"][-1]
        if role == "item" and trait.endswith("Item"):
            candidates[module].add(path["path"][-1])
        elif role == "adapter" and path["path"][-4] == "adapters":
            output = path["path"][-5]
            name = "".join(word.capitalize() for word in output.split("_"))
            if paths[str(impl["trait"]["id"])]["path"] == [
                *path["path"][:-4],
                "interface",
                name,
            ]:
                candidates[module].add(path["path"][-1])
    result = {}
    for module, names in candidates.items():
        if len(names) != 1:
            raise ValueError(
                f"{module}: expected one production implementation, found {sorted(names)}"
            )
        result[module] = names.pop()
    return result


def verify(library, expected, stdout, stderr, subjects):
    """Match the passing libtest owner to the checker's concrete Rust type."""
    passed = set(re.findall(r"(?m)^test (\S+) \.\.\. ok$", stdout))
    missing = set(expected)
    for line in stderr.splitlines():
        if not line.startswith("CONTRACT\t"):
            continue
        _, test, checker, subject = line.split("\t")
        if test not in missing or test not in passed:
            raise ValueError(f"expected one receipt from a passing member test: {test}")
        contract = expected[test]
        # A concrete member may carry a qualified kit type. Keep the full
        # subject when matching the checker, including its type argument.
        outer, separator, argument = subject.partition("<")
        module, _, member = outer.rpartition("::")
        if separator and not re.fullmatch(r"\w+(?:::\w+)+>", argument):
            raise ValueError(f"{test}: unexpected generic subject {subject}")
        if contract.shape == "method":
            owner, _, method = contract.checker.rpartition("::")
            instantiated = f"{library}::{owner}<{subject}>::{method}"
        else:
            instantiated = f"{library}::{contract.checker}<{subject}>"
        if (
            module != f"{library}::{contract.module}"
            or member != subjects[module]
            or checker != instantiated
        ):
            raise ValueError(f"{test}: unexpected {checker} on {subject}")
        missing.remove(test)
    if missing:
        raise ValueError(
            f"{library}: missing compiled collection checks {sorted(missing)}"
        )


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--package", help="Only check this exact Cargo package")
    parser.add_argument("--base", help="Git revision for detecting dropped collections")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[3] / "projects/ryo"
    specs = tomllib.loads((root / "tastemaker.toml").read_text())["specs"]
    previous, renamed = base_scope(root, args.base or base_revision())
    crates = {directory: package for package, directory in packages(root, None)}
    selected = [
        (crates[directory], directory, expected)
        for directory, expected in placements(
            root, crates, specs, previous, renamed
        ).items()
        if args.package is None or crates[directory]["name"] == args.package
    ]
    if not selected:
        parser.error("no compiled collection contracts discovered")
    documents = production_documents(root, selected)
    builds = {}
    for package_id, binary in binaries(root, selected):
        if package_id in builds:
            raise ValueError(f"multiple library test binaries for {package_id}")
        builds[package_id] = binary
    for package, directory, expected in selected:
        library, binary = builds[package["id"]]
        run = subprocess.run(
            [
                binary,
                "--exact",
                *sorted(expected),
                "--test-threads",
                "2",
                "--color",
                "never",
            ],
            cwd=directory,
            env=dict(os.environ, RYO_CONTRACT_RECEIPTS="1"),
            capture_output=True,
            text=True,
            check=False,
        )
        if run.returncode:
            print(run.stdout, run.stderr)
            run.check_returncode()
        subjects = production_subjects(
            json.loads(documents[package["id"]].read_text()), library, expected
        )
        verify(library, expected, run.stdout, run.stderr, subjects)
        print(f"{library}: verified {len(expected)} compiled collection contracts")


if __name__ == "__main__":
    main()
