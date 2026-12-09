"""Run each built domain package's prescribed suites against its work-order inventory."""
import argparse
import csv
import hashlib
import json
import re
import subprocess
import sys
import tomllib
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CORPORA_MANIFEST = ROOT.parents[1] / "tools" / "perf" / "runners" / "replay" / "corpora.toml"


def load_standard_corpora():
    with CORPORA_MANIFEST.open("rb") as stream:
        data = tomllib.load(stream)
    corpora = tuple(entry["name"] for entry in data.get("corpora", ()))
    if not corpora:
        raise ValueError(f"{CORPORA_MANIFEST}: must declare at least one [[corpora]] entry")
    return corpora


STANDARD_CORPORA = load_standard_corpora()
MULTI_CORPUS_PACKAGES = frozenset({
    "idiomatic-sh-ryo-table",
    "idiomatic-sh-ryo-symbols",
    "idiomatic-sh-ryo-tree",
    "idiomatic-sh-ryo-relations",
    "idiomatic-sh-ryo-operators",
    "idiomatic-sh-ryo-ryoql",
    "idiomatic-sh-ryo-plan",
    "idiomatic-sh-ryo-programs",
})
RESULT = re.compile(r"^test (\S+) \.\.\. (ok|FAILED|ignored)\b", re.M)
LIST = re.compile(r"^(\S+): test$", re.M)
SUMMARY = re.compile(r"^test result: ok\. (\d+) passed; 0 failed; 0 ignored; .*", re.M)


def command(args, cwd, *, capture_stderr=False):
    result = subprocess.run(
        args, cwd=cwd, stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT if capture_stderr else None, text=True, check=False,
    )
    if result.returncode:
        raise ValueError(f"{' '.join(args)} exited {result.returncode}\n{result.stdout}")
    return result.stdout


def inventory(path):
    with path.open() as stream:
        for line in stream:
            if line.startswith("source_rev\t"):
                return list(csv.DictReader(stream, fieldnames=line.rstrip("\n").split("\t"), delimiter="\t"))
    raise ValueError(f"{path}: missing inventory header")


def expected_cases(rows, prefix, root):
    cases = defaultdict(set)
    for row in rows:
        dest = row["destination_path"].removeprefix(prefix)
        if dest == "tests/fit.rs":
            name = row["test_name"]
            if not re.fullmatch(r"\w+(?:::\w+)*", name) or name in cases["fit"]:
                raise ValueError(f"invalid or repeated fit case: {name}")
            cases["fit"].add(name)
        elif dest.startswith("tests/suites/"):
            match = re.fullmatch(r"tests/suites/(\w+)/(contract|allocations)\.rs", dest)
            name = row["test_name"]
            if not match or not re.fullmatch(r"\w+(?:::\w+)*", name):
                raise ValueError(f"invalid suite destination or case: {dest} {name}")
            subject, role = match.groups()
            target = "contracts" if role == "contract" else role
            suite_shell = root / "tests" / "suites" / subject / f"{target}_suite.rs"
            single_shell = root / "tests" / "suites" / f"{subject}.rs"
            if suite_shell.is_file() or single_shell.is_file():
                cases[target].add(f"suites::{subject}::{role}::{name}")
            else:
                cases[target].add(f"suites::{subject}::{name}")
    return cases


def require_cases(label, required, actual):
    missing = required - actual
    if missing:
        raise ValueError(f"{label}: missing {', '.join(sorted(missing))}")


def libtest(cargo, args, package, required, isolated=False, subcases=None):
    invoke = [*cargo, *args, "--"]
    discovered = set(LIST.findall(command([*invoke, "--list", "--format", "terse"], package)))
    require_cases(f"{package.name} {' '.join(args)} discovery", required, discovered)
    if args == ["--test", "fit"] and discovered != required:
        raise ValueError(f"{package.name} fit: unprescribed {', '.join(sorted(discovered - required))}")
    if not discovered:
        raise ValueError(f"{package.name} {' '.join(args)}: empty libtest target")
    # Each row receipt must come from the exact libtest case that owns it.
    subcases = subcases or {}
    require_cases(f"{package.name} row owners", set(subcases), discovered)
    for test, names in sorted(subcases.items()):
        output = command([*invoke, "--exact", test, "--test-threads=1", "--format", "terse", "--color", "never", "--nocapture"], package)
        if SUMMARY.findall(output) != ["1"]:
            raise ValueError(f"{package.name} {test}: expected one passing test\n{output}")
        proved = set(re.findall(r"^case passed: (.+)$", output, re.M))
        require_cases(f"{package.name} {test}", names, proved)
    remaining = discovered - subcases.keys()
    # DHAT uses a process-global allocator. Even additional tests get their own process.
    batches = [{name} for name in sorted(remaining)] if isolated else ([remaining] if remaining else [])
    for batch in batches:
        flags = ["--exact", *sorted(batch)] if isolated or subcases else []
        output = command([*invoke, *flags, "--test-threads=1", "--format", "pretty", "--color", "never"], package)
        passed = {name for name, status in RESULT.findall(output) if status == "ok"}
        summary = SUMMARY.findall(output)
        if not summary or int(summary[-1]) != len(batch) or passed != batch:
            raise ValueError(f"{package.name} {' '.join(args)}: expected {sorted(batch)}\n{output}")
    print(f"{package.name} {' '.join(args)}: {len(discovered)} passed; {len(required)} prescribed", flush=True)


def validate_fixture(manifest):
    data = tomllib.loads(manifest.read_text())
    for key in ("corpus_revision", "engine_revision", "workload"):
        if not isinstance(data.get(key), str) or not data[key].strip():
            raise ValueError(f"{manifest}: missing capture provenance {key}")
    if not isinstance(data.get("files"), list) or not data["files"]:
        raise ValueError(f"{manifest}: empty fixture manifest")
    case = manifest.parent
    declared = set()
    roles = set()
    for entry in data["files"]:
        rel = Path(entry["path"])
        path = case / rel
        if rel.is_absolute() or ".." in rel.parts or path.resolve() != path or path == manifest or path in declared:
            raise ValueError(f"{manifest}: invalid fixture path {rel}")
        names = entry["roles"]
        if not isinstance(names, list) or not names or not set(names) <= {"input", "expected"} or len(names) != len(set(names)):
            raise ValueError(f"{manifest}: invalid fixture roles for {rel}")
        with path.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        if digest != entry["sha256"]:
            raise ValueError(f"{manifest}: SHA-256 mismatch for {rel}")
        declared.add(path)
        roles.update(names)
    if roles != {"input", "expected"}:
        raise ValueError(f"{manifest}: case requires both inputs and expected results")
    actual = {p for p in case.rglob("*") if p.is_file()} - {manifest}
    unlisted = sorted(str(p.relative_to(case)) for p in actual - declared)
    if unlisted:
        raise ValueError(f"{manifest}: unlisted fixture files: {', '.join(unlisted)}")


def validate_corpus_matrices(name, root, manifests):
    subjects = defaultdict(dict)
    for manifest in manifests:
        subjects[manifest.parent.parent][manifest.parent.name] = manifest
    extra_corpora = set(STANDARD_CORPORA) - {"django"}
    matrix_subjects = 0
    for subject, cases in sorted(subjects.items()):
        declared_matrix = any(
            tomllib.loads(manifest.read_text()).get("corpus_matrix") is True
            for manifest in cases.values()
        )
        requires_matrix = (
            declared_matrix
            or bool(extra_corpora & cases.keys())
            or (name in MULTI_CORPUS_PACKAGES and "django" in cases)
        )
        if not requires_matrix:
            continue
        matrix_subjects += 1
        missing = [corpus for corpus in STANDARD_CORPORA if corpus not in cases]
        if missing:
            rel = subject.relative_to(root).as_posix()
            raise ValueError(
                f"{name}: replay subject {rel} missing required standard corpora: {', '.join(missing)}"
            )
    if name in MULTI_CORPUS_PACKAGES and matrix_subjects == 0:
        raise ValueError(
            f"{name}: multi-corpus package requires a replay subject with all standard corpora ({', '.join(STANDARD_CORPORA)})"
        )


def unit_cases(rows, prefix):
    required = set()
    subcases = defaultdict(set)
    for row in rows:
        dest = row["destination_path"].removeprefix(prefix)
        path = Path(dest)
        if not dest.startswith("src/") or not (path.name.endswith("_test.rs") or path.name == "test.rs"):
            continue
        # Historical source predicates can be restated. Builders record the shipped Cargo name
        # in cargo_case when it differs, preserving the source predicate and its expectation.
        name = row.get("cargo_case") or row["test_name"]
        match = re.fullmatch(r"(\w+(?:::\w+)*)(?: \[(.+)\])?", name)
        if not match:
            raise ValueError(f"{dest}: supply the exact Cargo case for the source predicate {name!r}")
        module = "::".join(path.relative_to("src").with_suffix("").parts)
        case = f"{module}::{match[1]}"
        required.add(case)
        if match[2]:
            subcases[case].add(match[2])
    return required, subcases


def doctests(cargo, root, rows, prefix):
    # Rustdoc names doctests by source location. Match the pinned compile-fail case to
    # the line of its example instead of accepting some other passing compile-fail.
    output = command([*cargo, "--doc", "--", "--format", "pretty", "--color", "never"], root)
    for row in rows:
        dest = row["destination_path"].removeprefix(prefix)
        if not dest.startswith("src/") or not dest.endswith(".rs") or "doctest" not in row["what_it_proves"].lower():
            continue
        name = row["test_name"]
        if "compile_fail" not in (name + row["what_it_proves"]):
            # A public item's fully qualified rustdoc owner identifies a required runnable example.
            if re.fullmatch(r"\w+(?:::\w+)+", name):
                lines = (root / dest).read_text().splitlines()
                passed = re.findall(
                    rf"^test .*{re.escape(dest)} - {re.escape(name)} \(line (\d+)\) \.\.\. ok$",
                    output, re.M,
                )
                # Rustdoc may count a compile-only example as passed. Inspect the fence whose
                # location it reported; ordinary executable fences may include an edition.
                def runnable(number):
                    fence = re.search(r"(?:`{3,}|~{3,})(.*)$", lines[int(number) - 1])
                    if not fence:
                        return False
                    attributes = re.findall(r"[\w-]+", fence[1])
                    return not any(
                        a in {"no_run", "compile_fail", "should_panic", "ignore"} or a.startswith("ignore-")
                        for a in attributes
                    )
                if not any(runnable(number) for number in passed):
                    raise ValueError(f"{dest}: runnable doctest for {name} did not pass")
            continue
        source = (root / dest).read_text()
        examples = list(re.finditer(r"^.*?```compile_fail", source, re.M))
        if not examples:
            raise ValueError(f"{dest}: required compile-fail example missing")
        for example in examples:
            number = source.count("\n", 0, example.start()) + 1
            if not re.search(rf"^test .*{re.escape(dest)} - .*\(line {number}\) - compile fail \.\.\. ok$", output, re.M):
                raise ValueError(f"{dest}:{number}: compile-fail example did not pass")
    print(f"{root.name} --doc: verified", flush=True)


def check_package(package, workspace):
    root = Path(package["manifest_path"]).parent
    name = package["name"]
    dossier = workspace / "design/contracts/domain" / name.removeprefix("idiomatic-sh-ryo-")
    new_prefix = f"crates/ryo/{root.relative_to(workspace).as_posix()}/"
    legacy_prefix = f"crates/ryo/crates/domain/{name}/"
    rows = inventory(dossier / "tests.tsv")
    moves = inventory(dossier / "moves.tsv")
    prefix = new_prefix if any(r["destination_path"].startswith(new_prefix) for r in rows + moves) else legacy_prefix
    expected = expected_cases(rows, prefix, root)
    fixtures = root / "tests/fixtures"
    manifests = set(fixtures.glob("*/*/case.toml"))
    prescribed = {root / dest.removeprefix(prefix) for row in moves
                  if (dest := row["destination_path"]).startswith(prefix + "tests/fixtures/")}
    for path in prescribed:
        if not path.is_file():
            raise ValueError(f"{name}: required fixture missing: {path}")
    for file in fixtures.rglob("*"):
        if file.is_symlink() or file.is_file() and file not in prescribed and not any(m.parent in file.parents for m in manifests):
            raise ValueError(f"{file}: fixture outside a declared case")
    for manifest in sorted(manifests):
        validate_fixture(manifest)
    validate_corpus_matrices(name, root, manifests)

    cargo = ["cargo", "test", "--quiet", "--locked", "--all-features", "-p", name]
    targets = {t["name"] for t in package["targets"] if "test" in t["kind"]}
    require_cases(f"{name} Cargo targets", set(expected), targets)
    # A required suite file without a named test in the independent dossier cannot prove anything.
    for file in (root / "tests/suites").glob("*/*.rs"):
        role = file.stem
        if role in {"contracts_suite", "allocations_suite"}:
            # A role registry is the external declaration of the neighboring case file.
            role = "contract" if role == "contracts_suite" else "allocations"
            rust = [line.strip() for line in file.read_text().splitlines()
                    if line.strip() and not line.lstrip().startswith("//")]
            if rust != [f"mod {role};"] or not file.with_name(f"{role}.rs").is_file():
                raise ValueError(f"{file}: invalid native suite module declaration")
        target = "contracts" if role == "contract" else role
        subject = file.parent.name
        if not any(
            case.startswith((f"suites::{subject}::{role}::", f"suites::{subject}::"))
            for case in expected[target]
        ):
            raise ValueError(f"{file}: no prescribed work-order cases")
    for row in moves:
        dest = row["destination_path"].removeprefix(prefix)
        if dest in ("tests/contracts.rs", "tests/allocations.rs") and Path(dest).stem not in expected:
            raise ValueError(f"{name}: {dest} has no prescribed cases in tests.tsv")
    for target, names in sorted(expected.items()):
        libtest(cargo, ["--test", target], root, names, target == "allocations")
    required_units, subcases = unit_cases(rows, prefix)
    if required_units:
        libtest(cargo, ["--lib"], root, required_units, subcases=subcases)
    doctests(cargo, root, rows, prefix)
    # Native BDD and UI keep their own runners and IDs.
    destinations = {row["destination_path"].removeprefix(prefix) for row in moves + rows}
    if "tests/bdd.rs" in destinations:
        features = {root / d for d in destinations if d.startswith("tests/") and d.endswith(".feature")}
        expected_scenarios = {m.group(1) for f in features for m in
                              re.finditer(r"^\s*Scenario(?: Outline)?:\s*(.+?)\s*$", f.read_text(), re.M)}
        if not expected_scenarios:
            raise ValueError(f"{name}: native BDD inventory has no scenarios")
        prescribed_scenarios = {r["test_name"].removeprefix("Scenario: ") for r in rows
                                if r["test_name"].startswith("Scenario: ")}
        require_cases(f"{name} BDD scenario inventory", prescribed_scenarios, expected_scenarios)
        output = command([*cargo, "--test", "bdd"], root, capture_stderr=True)
        for scenario in expected_scenarios:
            if scenario not in output:
                raise ValueError(f"{name}: native BDD did not report {scenario}")
        summaries = re.findall(r"(\d+) scenarios? \((\d+) passed\)", output)
        if not summaries or sum(int(passed) for _, passed in summaries) < len(expected_scenarios):
            raise ValueError(f"{name}: missing all-passed native BDD summary\n{output}")
    if "tests/compile_fail.rs" in destinations:
        cases = sorted(d for d in destinations if d.startswith("tests/ui/") and d.endswith(".rs"))
        output = command([*cargo, "--test", "compile_fail", "--", "--nocapture", "--format", "pretty", "--color", "never"], root, capture_stderr=True)
        result = SUMMARY.search(output)
        if not result or int(result[1]) < 1 or not cases:
            raise ValueError(f"{name}: missing native UI result")
        for case in cases:
            if not (root / case).with_suffix(".stderr").is_file() or not re.search(
                rf"test {re.escape(case)} .*?ok", output
            ):
                raise ValueError(f"{name}: missing native diagnostic proof for {case}")


def check_local_dependency(owner, dep, joined, instrumentation):
    """Permit joined members and the independently owned instrumentation package."""
    if not dep.get("path"):
        return
    path = Path(dep["path"]).resolve()
    if path in joined:
        return
    if path == instrumentation and dep["name"] == "idiomatic-instrumentation":
        return
    raise ValueError(f"{owner} depends on a local package outside the joined graph: {path}")


def joined_packages(product):
    """Check the two Cargo roots and return the real members of the refactor workspace."""
    joined_root = product / "tmp"
    manifests = [tomllib.loads((root / "Cargo.toml").read_text()) for root in (product, joined_root)]
    released, joined = [doc["workspace"] for doc in manifests]
    if joined["lints"] != released["lints"]:
        raise ValueError("joined compiler lints differ from the released product")
    for key in ("edition", "rust-version", "license", "repository"):
        if joined["package"][key] != released["package"][key]:
            raise ValueError(f"joined workspace.package.{key} differs from the released product")
    for key in joined["dependencies"].keys() & released["dependencies"].keys():
        if joined["dependencies"][key] != released["dependencies"][key]:
            raise ValueError(f"joined dependency {key} differs from the released product")
    for profile in ("dev", "bench", "release"):
        if manifests[0]["profile"][profile] != manifests[1]["profile"][profile]:
            raise ValueError(f"joined profile.{profile} differs from the released product")

    def members(root):
        metadata = json.loads(command(
            ["cargo", "metadata", "--no-deps", "--locked", "--offline", "--format-version", "1"], root
        ))
        if Path(metadata["workspace_root"]) != root:
            raise ValueError(f"Cargo selected {metadata['workspace_root']} instead of {root}")
        return {Path(pkg["manifest_path"]).parent: pkg for pkg in metadata["packages"]
                if pkg["id"] in metadata["workspace_members"]}

    old, new = members(product), members(joined_root)
    instrumentation = (product.parents[1] / "tools/perf/instrumentation/interface").resolve()
    for owner, package in new.items():
        if owner in old:
            raise ValueError(f"{owner} belongs to both workspaces")
        for dep in package["dependencies"]:
            check_local_dependency(owner, dep, new, instrumentation)
    for pattern in ("crates/kernel/*/Cargo.toml", "crates/kernel/table/interface/Cargo.toml", "crates/kernel/table/adapters/*/Cargo.toml", "crates/languages/interface/Cargo.toml", "crates/languages/adapters/*/Cargo.toml", "crates/engine/Cargo.toml", "crates/workflows/*/Cargo.toml", "crates/edges/*/Cargo.toml"):
        for path in product.glob(pattern):
            if path.parent not in new:
                raise ValueError(f"built package missing from joined Cargo workspace: {path}")
    return new.values()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--workspace", type=Path, default=ROOT)
    parser.add_argument("--package", help="verify one joined domain package by its Cargo name")
    args = parser.parse_args()
    workspace = args.workspace.resolve()
    joined = joined_packages(workspace)
    domains = workspace / "crates/kernel"
    packages = [p for p in joined if domains in Path(p["manifest_path"]).parent.parents
                and "adapters" not in Path(p["manifest_path"]).parent.relative_to(domains).parts
                and (not args.package or p["name"] == args.package)]
    if not packages:
        raise ValueError("no matching joined domain Cargo packages")
    for package in packages:
        check_package(package, workspace)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, TypeError) as error:
        sys.exit(str(error))
