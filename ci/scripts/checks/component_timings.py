"""Compare verified component and point clocks against a Git baseline on the same runner."""

import argparse
import importlib.util
import inspect
import json
import os
import statistics
import subprocess
import sys
import tempfile
from collections import Counter, defaultdict
from contextlib import contextmanager
from dataclasses import dataclass, replace
from functools import partial
from hashlib import file_digest, sha256
from pathlib import Path
from uuid import uuid4

import tomllib

# Increment when the measured clock boundaries or the timing receipt format change.
TIMING_PROTOCOL = 1
CLOCKS = ("wall_ns", "thread_cpu_ns")
PAIRS = 5
REPO_ROOT = Path(__file__).resolve().parents[3]
# Paths whose edits can change ryo component timing binaries, captures, or measurement logic,
# including all Cargo and rustup configuration ancestors resolved from `projects/ryo`.
TIMING_INPUTS = (
    "projects/ryo/crates",
    "projects/ryo/tools",
    "projects/ryo/Cargo.toml",
    "projects/ryo/Cargo.lock",
    "projects/ryo/.cargo",
    "projects/ryo/rust-toolchain.toml",
    "projects/ryo/rust-toolchain",
    "projects/.cargo",
    "projects/rust-toolchain.toml",
    "projects/rust-toolchain",
    "tools/perf/instrumentation",
    "tools/perf/runners/profiler",
    "tools/perf/runners/replay",
    ".cargo",
    "rust-toolchain.toml",
    "rust-toolchain",
    "ci/scripts/checks/component_timings.py",
)
_VERIFIER_BINARIES: dict[tuple[Path, Path | None], str] = {}


@dataclass(frozen=True)
class Contract:
    """Minimal manifest fingerprint retained for scope matching and ownership-move equality."""

    outputs: frozenset[str] = frozenset()
    points: tuple[tuple[str, tuple[tuple[str, str], ...]], ...] = ()
    batch_clock: str | None = None


@dataclass(frozen=True)
class ComponentCapture:
    digest: str
    workload: str
    source: str
    single_point: str | None
    keyed: bool
    point_calls: tuple
    contract: Contract
    entry_clock: str | None = None
    stored_workload: str | None = None


def build_verifier_binary(repo_root: Path, target_dir: Path | None = None) -> str:
    """Build and cache the native Rust `ryo-replay` verifier binary for `repo_root`."""
    key = (repo_root.resolve(), target_dir.resolve() if target_dir else None)
    if key in _VERIFIER_BINARIES:
        return _VERIFIER_BINARIES[key]
    env = dict(os.environ)
    if target_dir is not None:
        env["CARGO_TARGET_DIR"] = str(target_dir)
    compiled = subprocess.check_output(
        [
            "cargo",
            "build",
            "--locked",
            "--package",
            "idiomatic-sh-ryo-replay",
            "--bin",
            "ryo-replay",
            "--message-format=json-render-diagnostics",
        ],
        cwd=repo_root / "projects/ryo",
        env=env,
        text=True,
    )
    binaries = [
        artifact["executable"]
        for line in compiled.splitlines()
        if (artifact := json.loads(line)).get("reason") == "compiler-artifact"
        and artifact["target"]["name"] == "ryo-replay"
        and "bin" in artifact["target"]["kind"]
        and artifact["executable"]
    ]
    (binary,) = binaries
    _VERIFIER_BINARIES[key] = binary
    return binary


def rust_verifier(repo_root: Path, target_dir: Path | None = None):
    """Return a verifier callable backed by `repo_root`'s native Rust `ryo-replay verify-report`."""

    def verify(directory, operation, transcript):
        binary = build_verifier_binary(repo_root, target_dir)
        completed = subprocess.run(
            [
                binary,
                "verify-report",
                "--directory",
                str(directory),
                "--operation",
                operation,
            ],
            input=transcript,
            text=True,
            capture_output=True,
            check=False,
        )
        if completed.returncode != 0:
            raise ValueError(
                completed.stderr.strip()
                or f"ryo-replay verify-report failed ({completed.returncode})"
            )
        return json.loads(completed.stdout.strip() or "null")

    return verify


def default_verifier(target_dir: Path | None = None):
    """Default candidate-arm transcript verifier (native Rust `ryo-replay`)."""
    return rust_verifier(REPO_ROOT, target_dir)


def rust_inventory(repo_root: Path, target_dir: Path | None = None):
    """Load component capture inventory via native Rust `ryo-replay inventory --json`."""

    def load(directory, selected=None):
        binary = build_verifier_binary(repo_root, target_dir)
        command = [binary, "inventory", "--directory", str(directory), "--json"]
        if selected is not None:
            command.extend(["--case", selected])
        completed = subprocess.run(
            command,
            text=True,
            capture_output=True,
            check=False,
        )
        if completed.returncode != 0:
            raise ValueError(
                completed.stderr.strip()
                or f"ryo-replay inventory failed ({completed.returncode})"
            )
        raw = json.loads(completed.stdout)
        operations = {}
        for operation, fixtures in raw.items():
            operations[operation] = {
                rel: ComponentCapture(
                    item["digest"],
                    item["workload"],
                    item["source"],
                    item["single_point"],
                    item["keyed"],
                    tuple((pt, calls) for pt, calls in item["point_calls"]),
                    Contract(
                        outputs=frozenset(item["outputs"]),
                        points=tuple(
                            (pt, tuple((k, v) for k, v in counts))
                            for pt, counts in item["points"]
                        ),
                        batch_clock=item["batch_clock"],
                    ),
                    item["entry_clock"],
                    item["stored_workload"],
                )
                for rel, item in fixtures.items()
            }
        return operations

    return load


def default_inventory_loader(target_dir: Path | None = None):
    """Default component capture inventory loader (native Rust `ryo-replay inventory --json`)."""
    return rust_inventory(REPO_ROOT, target_dir)


def workspace_members(root):
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
        cwd=root,
        text=True,
    )
    data = json.loads(metadata)
    members = set(data["workspace_members"])
    return {
        package["name"]: (package, Path(package["manifest_path"]).parent)
        for package in data["packages"]
        if package["id"] in members
    }


def captures(directory, selected=None):
    """Only components have production ownership and a timing comparison."""
    return default_inventory_loader()(directory, selected)


def build_binary(root, package, profile=(), environment=None):
    package_metadata = package["metadata"] or {}
    target = (
        package_metadata.get("ryo", {})
        .get("performance", {})
        .get("component-replay", {"kind": "bench", "name": "performance"})
    )
    kind, name = target["kind"], target["name"]
    if kind not in {"bench", "test"} or not any(
        declared["name"] == name and kind in declared["kind"]
        for declared in package["targets"]
    ):
        raise ValueError(f"{package['name']}: undeclared {kind} replay target {name!r}")
    compiled = subprocess.check_output(
        [
            "cargo",
            "build",
            *profile,
            "--locked",
            f"--{kind}",
            name,
            "--package",
            package["name"],
            "--message-format=json-render-diagnostics",
        ],
        cwd=root,
        env=environment,
        text=True,
    )
    binaries = [
        artifact["executable"]
        for line in compiled.splitlines()
        if (artifact := json.loads(line)).get("reason") == "compiler-artifact"
        and artifact["target"]["name"] == name
        and kind in artifact["target"]["kind"]
        and artifact["package_id"] == package["id"]
        and artifact["executable"]
    ]
    (binary,) = binaries
    return binary


def run_case(binary, directory, operation, echo):
    """Each operation starts a fresh benchmark process."""
    result = subprocess.check_output(
        [binary, "--case", operation, "--samples", "1"],
        cwd=directory,
        env=dict(os.environ, RYO_REPLAY_FORMAT="text"),
        text=True,
    )
    if echo:
        print(result, end="", flush=True)
    return result


def checked_output(
    binary,
    directory,
    operation,
    fixtures,
    *,
    echo=False,
    checks=None,
):
    result = run_case(binary, directory, operation, echo)
    verifier = default_verifier() if checks is None else checks
    if isinstance(verifier, tuple):
        verify, dispatch = verifier
        enclosed = {f.digest for f in fixtures.values() if f.entry_clock}
        verify(
            operation,
            {f.digest: f.contract for f in fixtures.values()},
            result,
            {f.digest: f.single_point for f in fixtures.values() if f.single_point},
            **({"required_enclosures": enclosed} if enclosed else {}),
        )
        key = dispatch(result, required=any(f.keyed for f in fixtures.values()))
        return result, key
    key = verifier(directory, operation, result)
    return result, key


def read_clocks(operation, fixtures, output):
    """Index each positive observation by its named capture, scope and clock."""
    names = {f.digest: name for name, f in fixtures.items()}
    if len(names) != len(fixtures):
        raise ValueError(
            f"{operation}: identical manifests have ambiguous capture names"
        )
    observations = {}
    calls = {}
    name = None
    for line in output.splitlines():
        fields = line.split("\t")
        if fields[:2] == ["REPLAY", operation]:
            metrics = dict(item.split("=", 1) for item in fields[2:])
            name = names[metrics["capture"]]
            scope = "operation"
        elif fields[0] == "POINT" and name is not None:
            metrics = dict(item.split("=", 1) for item in fields[2:])
            scope = f"point.{fields[1]}"
            calls[name, fields[1]] = int(metrics["calls"])
        else:
            continue
        for clock in CLOCKS:
            key = (name, scope, clock)
            value = int(metrics[clock])
            if key in observations or value < 0:
                raise ValueError(f"{operation} {key}: duplicate or negative timing")
            observations[key] = value
    expected = {
        (name, point): count
        for name, f in fixtures.items()
        for point, count in f.point_calls
    }
    if calls != expected:
        raise ValueError(
            f"{operation}: timed point calls differ from capture: {calls} vs {expected}"
        )
    return observations


def verified_files(directory, files):
    """Verify every pin and reject physical or logical aliases inside a capture."""
    names = set()
    directory = directory.resolve()
    for item in files:
        name = item["path"]
        aliases = {name, item.get("literal_path", name)}
        if names & aliases:
            return False
        names.update(aliases)
        for alias in aliases:
            path = Path(alias)
            if path.is_absolute() or ".." in path.parts or path.as_posix() != alias:
                return False
        artifact = directory / name
        if artifact.resolve() != artifact or not artifact.is_file():
            return False
        if artifact.stat().st_nlink != 1:
            return False
        with artifact.open("rb") as stream:
            if file_digest(stream, "sha256").hexdigest() != item["sha256"]:
                return False
    return True


def added_answers(directories, name, before, after):
    """Require unchanged manifests except additional, independently pinned answers."""
    manifests = []
    for directory, capture in zip(directories, (before, after), strict=True):
        path = directory / "tests/fixtures" / name
        if path.resolve() != directory.resolve() / "tests/fixtures" / name:
            return False
        data = path.read_bytes()
        if sha256(data).hexdigest() != capture.digest:
            raise ValueError(f"{path}: capture changed during inventory")
        manifests.append(tomllib.loads(data.decode()))
    old, new = manifests
    original, current = old.pop("files", None), new.pop("files", None)
    if not original or not current:
        return False
    # TOML booleans, integers and floats can compare equal in Python.
    if len(current) <= len(original) or json.dumps(
        old, sort_keys=True, default=repr
    ) != json.dumps(new, sort_keys=True, default=repr):
        return False
    known = {item["path"] for item in original}
    if [item for item in current if item["path"] in known] != original:
        return False
    for item in current:
        if item["path"] not in known and (
            item["roles"] != ["expected"] or set(item) != {"path", "roles", "sha256"}
        ):
            return False
    return all(
        verified_files((directory / "tests/fixtures" / name).parent, files)
        for directory, files in zip(directories, (original, current), strict=True)
    )


def common_captures(before, after, *, same_package=True, directories=None):
    """Map baseline paths to candidate paths, preserving distinct workloads on moves."""
    matched = {
        name: name
        for name in before.keys() & after.keys()
        if before[name].workload == after[name].workload
        or (same_package and before[name].workload == after[name].stored_workload)
    }

    def remaining(fixtures, used):
        groups = defaultdict(list)
        for name in sorted(fixtures.keys() - set(used)):
            groups[fixtures[name].workload].append(name)
        return groups

    old = remaining(before, matched)
    new = remaining(after, matched.values())
    for workload in sorted(old.keys() & new.keys()):
        if len(old[workload]) != 1 or len(new[workload]) != 1:
            raise ValueError(
                f"ambiguous moved workload: {old[workload]} -> {new[workload]}"
            )
        source, target = old[workload][0], new[workload][0]
        print(f"MOVED {source} -> {target}")
        matched[source] = target
    retired = before.keys() - matched.keys()
    added = after.keys() - set(matched.values())
    for name in sorted(retired - added):
        print(f"RETIRED {name}")
    for name in sorted(added - retired):
        print(f"NEW {name}")
    for name in sorted(retired & added):
        if (
            same_package
            and directories
            and added_answers(directories, name, before[name], after[name])
        ):
            print(f"ADDED expected artifacts {name}")
            matched[name] = name
            continue
        print(
            f"CHANGED {name}: {before[name].workload} -> {after[name].workload}; unpriced"
        )
    return matched


def matched_scopes(fixtures, pairs):
    scopes = set()
    for source, name in sorted(pairs.items()):
        before, after = fixtures[0][source], fixtures[1][name]
        same_boundary = (
            before.single_point == after.single_point
            and before.contract.batch_clock == after.contract.batch_clock
        )
        if same_boundary:
            scopes.add((name, "operation"))
        for point, _ in set(before.point_calls) & set(after.point_calls):
            scopes.add((name, f"point.{point}"))
        for point, calls in sorted(set(before.point_calls) ^ set(after.point_calls)):
            print(f"UNPRICED {name} point.{point} calls={calls}: timed work changed")
        if not same_boundary:
            print(f"UNPRICED {name} operation: timing boundary changed")
    return scopes


def window(sample, names, reverse):
    """Interleave five fresh, independently verified processes per arm; reverse who goes first."""
    samples = defaultdict(list)
    for pair in range(PAIRS):
        order = (1, 0) if (pair + reverse) % 2 else (0, 1)
        readings = {arm: sample(arm) for arm in order}
        old = {k: v for k, v in readings[0].items() if k[0] in names}
        new = {k: v for k, v in readings[1].items() if k[0] in names}
        if (
            old.keys() != new.keys()
            or not old
            or (pair and samples.keys() != old.keys())
        ):
            raise ValueError(
                "missing, extra, or unstable timed points for matched workload"
            )
        for key, value in old.items():
            samples[key].append((value, new[key]))
    return samples


def deterioration(samples):
    # Demand a material paired change in four out of five observations. A 10us
    # floor limits LTO=off code-alignment and runner jitter on 1-4us micro-captures
    # (workloads under 40us require >10us slowdown; workloads >=40us catch >25%).
    return {
        key
        for key, pairs in samples.items()
        if sum(new - old > max(old * 0.25, 10_000) for old, new in pairs) >= 4
    }


def compare(label, sample, names, report_failure=print):
    # Warm both binaries/files before collecting paired measurements.
    sample(0)
    sample(1)
    first = window(sample, names, 0)
    suspect = deterioration(first)
    for (name, scope, clock), pairs in sorted(first.items()):
        if scope == "operation":
            old, new = zip(*pairs, strict=True)
            print(
                f"{label} {name} {clock}: median {statistics.median(old):g} -> {statistics.median(new):g}"
            )
    if suspect:
        second = window(sample, names, 1)
        if first.keys() != second.keys():
            raise ValueError(f"{label}: measured points changed in confirmation")
        confirmed = suspect & deterioration(second)
        for key in sorted(confirmed):
            report_failure(
                f"REGRESSION {label} {' '.join(key)} pairs(ns)={first[key]} / {second[key]}"
            )
        return bool(confirmed)
    return False


def inventory(root, members, package_name, operation):
    found = {}
    for name, (package, directory) in members.items():
        if not directory.is_relative_to(root / "crates"):
            continue
        if package_name is not None and package_name != name:
            continue
        cases = captures(directory, operation)
        if cases:
            found[name] = (package, directory, cases)
    return found


def reference_verifier(reference, target_dir=None):
    """Use the baseline checkout's native Rust verifier or legacy Python verification rules."""
    if (reference / "tools/perf/runners/replay/src/bin/ryo_replay.rs").is_file():
        return rust_verifier(reference, target_dir)
    path = reference / "ci/scripts/checks/component_replays.py"
    if not path.is_file():
        return None
    # Relative imports use the package name as their cache key. Give every
    # baseline its own namespace, including when a checkout path is reused.
    spec = importlib.util.spec_from_file_location(
        f"_ryo_reference_checks_{uuid4().hex}",
        path,
        submodule_search_locations=[str(path.parent)],
    )
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    try:
        spec.loader.exec_module(module)
    finally:
        # The returned functions retain their imported globals. Drop the
        # temporary package tree even if a baseline fails during import.
        for name in tuple(sys.modules):
            if name == spec.name or name.startswith(spec.name + "."):
                sys.modules.pop(name, None)
    if (
        getattr(module, "TIMING_PROTOCOL", 1) != TIMING_PROTOCOL
        or not hasattr(module, "verify_report")
        or not hasattr(module, "dispatched_key")
        or "required" not in inspect.signature(module.dispatched_key).parameters
        or "single_points" not in inspect.signature(module.verify_report).parameters
    ):
        return None
    if "contracts" in inspect.signature(module.verify_report).parameters:
        if hasattr(module, "captures"):
            def verify_legacy_dir(directory, operation, transcript):
                legacy_fixtures = module.captures(directory, operation)[operation]
                enclosed = {
                    f.digest for f in legacy_fixtures.values() if f.entry_clock
                }
                module.verify_report(
                    operation,
                    {f.digest: f.contract for f in legacy_fixtures.values()},
                    transcript,
                    {
                        f.digest: f.single_point
                        for f in legacy_fixtures.values()
                        if f.single_point
                    },
                    **({"required_enclosures": enclosed} if enclosed else {}),
                )
                return module.dispatched_key(
                    transcript,
                    required=any(f.keyed for f in legacy_fixtures.values()),
                )

            return verify_legacy_dir
        return module.verify_report, module.dispatched_key

    # Older checkouts verify a digest multiset. Keep their clock comparisons
    # priceable while each checkout verifies its own report format.
    def verify(operation, contracts, *args, **kwargs):
        return module.verify_report(
            operation, Counter(contracts.keys()), *args, **kwargs
        )

    return verify, module.dispatched_key


def collect(
    binaries,
    directories,
    operation,
    fixtures,
    arm,
    reference_checks=None,
    scopes=None,
    pairs=None,
):
    options = {"checks": reference_checks} if arm == 0 and reference_checks else {}
    stdout, _ = checked_output(
        binaries[arm], directories[arm], operation, fixtures[arm], **options
    )
    clocks = read_clocks(operation, fixtures[arm], stdout)
    if arm == 0 and pairs is not None:
        clocks = {
            (pairs[path], scope, clock): value
            for (path, scope, clock), value in clocks.items()
            if path in pairs
        }
    return (
        clocks
        if scopes is None
        else {k: v for k, v in clocks.items() if k[:2] in scopes}
    )


def output_contracts(root):
    """Count each required comparison per package, operation and pinned input."""
    contracts = defaultdict(Counter)
    packages_by_path = {}
    owners = defaultdict(set)
    for path in sorted((root / "crates").glob("**/tests/fixtures/**/case.toml")):
        capture = tomllib.loads(path.read_text(encoding="utf-8"))
        declarations = capture.get("expected_outputs", {})
        if not declarations:
            continue
        package = path.relative_to(root).as_posix().partition("/tests/fixtures/")[0]
        if package not in packages_by_path:
            manifest = root / package / "Cargo.toml"
            packages_by_path[package] = tomllib.loads(
                manifest.read_text(encoding="utf-8")
            )["package"]["name"]
        try:
            inputs = tuple(
                sorted(f["sha256"] for f in capture["files"] if "input" in f["roles"])
            )
        except KeyError as error:
            raise ValueError(f"{path}: incomplete artifact inventory") from error
        if not inputs:
            raise ValueError(f"{path}: output contract lacks a pinned input")
        owner = packages_by_path[package]
        for operation, names in declarations.items():
            contracts[owner, operation, inputs].update(set(names))
            owners[operation].add((owner, root / package))
    return contracts, owners


def component_workloads(directory, operation):
    """Ignore only the manifest digest, which includes unrelated sibling selectors."""
    workloads = {}
    for capture in captures(directory, operation).get(operation, {}).values():
        if capture.workload in workloads:
            raise ValueError(f"{directory}/{operation}: ambiguous moved workload")
        workloads[capture.workload] = replace(capture, digest="")
    return workloads


def ownership_moves(before, after):
    """A complete component operation can change its sole owning package once."""
    moves = {}
    for operation in sorted(before.keys() & after.keys()):
        if len(before[operation]) != 1 or len(after[operation]) != 1:
            continue
        ((source, old_dir),) = before[operation]
        ((target, new_dir),) = after[operation]
        if source == target:
            continue
        original = component_workloads(old_dir, operation)
        if original and original == component_workloads(new_dir, operation):
            moves[operation] = source, target
    return moves


def retired_members(reference, candidate, before, after):
    """A removed member must be absent by name and by its original workspace path."""
    return {
        name
        for name, (_, directory) in before.items()
        if name not in after
        and directory.is_relative_to(reference)
        and not (candidate / directory.relative_to(reference)).exists()
    }


def verify_output_coverage(reference, candidate, retired=frozenset()):
    """Detect removed checks on existing workloads, independent of fixture paths."""
    previous, before = output_contracts(reference)
    current, after = output_contracts(candidate)
    moves = ownership_moves(before, after)
    for (package, operation, inputs), required in previous.items():
        if operation not in after and package in retired:
            continue
        target = moves[operation][1] if operation in moves else package
        if missing := required - current[target, operation, inputs]:
            raise ValueError(
                f"{package}/{operation} input {inputs}: removed expected outputs {dict(missing)}"
            )
    return moves


def paired_inventory(roots, members, package_name, selected, moves, retired):
    """Group operations by their two actual binaries, including either end of a move."""
    moves = {
        operation: pair
        for operation, pair in moves.items()
        if (selected is None or selected == operation)
        and (package_name is None or package_name in pair)
    }

    def grouped(root, arm):
        groups = {}
        found = inventory(root, members[arm], None if moves else package_name, selected)
        for name, (package, directory, cases) in found.items():
            for operation, fixtures in cases.items():
                if arm == 0 and operation not in moves and name in retired:
                    print(f"RETIRED member {name}/{operation}")
                    continue
                pair = moves.get(operation, (name, name))
                if moves and package_name is not None and package_name not in pair:
                    continue
                if pair[arm] != name:
                    raise ValueError(f"{name}/{operation}: unexpected timing owner")
                group = groups.setdefault(pair, (package, directory, {}))
                group[2][operation] = fixtures
        for operation, pair in moves.items():
            if pair not in groups or operation not in groups[pair][2]:
                raise ValueError(f"{pair[arm]}/{operation}: missing timing owner")
        return groups

    return grouped(roots[0], 0), grouped(roots[1], 1)


def run(reference, candidate, target, package_name, selected):
    roots = (reference / "projects/ryo", candidate / "projects/ryo")
    members = tuple(workspace_members(root) for root in roots)
    retired = retired_members(*roots, *members)
    moves = verify_output_coverage(*roots, retired)
    old, new = paired_inventory(roots, members, package_name, selected, moves, retired)
    if not new:
        raise ValueError("no candidate component captures registered for the selection")
    if not old:
        print("NEW: no baseline captures for this selection.")
        return 0
    # Asymptote reports the tail of stderr when Cargo writes build progress.
    # Keep the full transcript on stdout and repeat actionable failures after all builds.
    failures = []

    def report_failure(message):
        print(message, flush=True)
        failures.append(message)

    def failed():
        for reason in failures:
            print(reason, file=sys.stderr)
        print(
            f"Component timing gate failed ({len(failures)} total).",
            file=sys.stderr,
        )
        return 1

    checks = reference_verifier(reference)
    if checks is None:
        report_failure(
            "UNPRICED: existing captures require a compatible baseline verifier."
        )
        return failed()
    lost = False
    for removed, _ in sorted(old.keys() - new.keys()):
        report_failure(f"RETIRED package {removed}")
        lost = True
    regressed = False
    compared = 0
    built = {}
    for pair, (new_pkg, new_dir, new_cases) in new.items():
        old_owner, pkg = pair
        if pair not in old:
            print(f"NEW package {pkg}: timing baseline starts with this revision")
            continue
        old_pkg, old_dir, old_cases = old[pair]
        if old_owner != pkg:
            print(f"MOVED components {old_owner} -> {pkg}: {sorted(old_cases)}")
        for removed in sorted(old_cases.keys() - new_cases.keys()):
            report_failure(f"RETIRED {pkg}/{removed}")
            lost = True
        for added in sorted(new_cases.keys() - old_cases.keys()):
            print(f"NEW {pkg}/{added}: timing baseline starts with this revision")
        binaries = []
        for root, arm, name, metadata in zip(
            roots, ("reference", "head"), pair, (old_pkg, new_pkg), strict=True
        ):
            # Separate Cargo target directories prevent either arm overwriting the other.
            env = dict(
                os.environ,
                CARGO_TARGET_DIR=str(target / arm),
                CARGO_PROFILE_RELEASE_LTO="off",
                CARGO_PROFILE_RELEASE_CODEGEN_UNITS="16",
            )
            if (arm, name) not in built:
                built[arm, name] = build_binary(root, metadata, ("--release",), env)
            binaries.append(built[arm, name])
        directories = None
        if old_dir.is_relative_to(roots[0]):
            package_path = old_dir.relative_to(roots[0])
            if new_dir == roots[1] / package_path:
                directories = (old_dir, new_dir)
        for operation in sorted(old_cases.keys() & new_cases.keys()):
            old_fixtures = old_cases[operation]
            label = f"{pkg}/{operation}"
            fixtures = (old_fixtures, new_cases[operation])
            print(label, flush=True)
            pairs = common_captures(
                *fixtures, same_package=old_owner == pkg, directories=directories
            )
            scopes = matched_scopes(fixtures, pairs)
            names = {name for name, _ in scopes}
            for source in sorted(old_fixtures):
                if pairs.get(source) not in names:
                    report_failure(
                        f"UNPRICED {label}/{source}: lost baseline comparison"
                    )
                    lost = True
                    continue
                # A cheaper algorithm can call a point less often. Removing
                # its last observation loses coverage even if the outer clock survives.
                name = pairs[source]
                observed = dict(fixtures[1][name].point_calls)
                for point, calls in old_fixtures[source].point_calls:
                    if calls > 0 and observed.get(point, 0) <= 0:
                        report_failure(
                            f"UNPRICED {label}/{name} point.{point} calls={calls}: "
                            "lost baseline point"
                        )
                        lost = True
            if not names:
                continue
            sample = partial(
                collect,
                binaries,
                (old_dir, new_dir),
                operation,
                fixtures,
                reference_checks=checks,
                scopes=scopes,
                pairs=pairs,
            )
            regressed |= compare(label, sample, names, report_failure)
            compared += len(names)
    if not compared:
        print("UNPRICED: all selected named workloads changed.")
    print(f"Compared {compared} named component captures on the same runner.")
    return failed() if regressed or lost else 0


def base_revision():
    if path := os.environ.get("GITHUB_EVENT_PATH"):
        event = json.loads(Path(path).read_text())
        if event.get("pull_request"):
            return event["pull_request"]["base"]["sha"]
        if (before := event.get("before")) and before.strip("0"):
            return before
    return "HEAD^"


def has_timing_input_changes(root: Path, revision: str) -> bool:
    """Whether any ryo component timing input changed between `revision` and the working tree."""
    commit = subprocess.check_output(
        ["git", "rev-parse", "--verify", "--end-of-options", f"{revision}^{{commit}}"],
        cwd=root,
        text=True,
    ).strip()
    diff = subprocess.check_output(
        ["git", "diff", "--name-only", commit, "--", *TIMING_INPUTS],
        cwd=root,
        text=True,
    ).strip()
    if diff:
        return True
    untracked = subprocess.check_output(
        ["git", "status", "--porcelain", "--untracked-files=normal", "--", *TIMING_INPUTS],
        cwd=root,
        text=True,
    ).strip()
    return bool(untracked)


@contextmanager
def checkout(root, revision):
    commit = subprocess.check_output(
        ["git", "rev-parse", "--verify", "--end-of-options", f"{revision}^{{commit}}"],
        cwd=root,
        text=True,
    ).strip()
    with tempfile.TemporaryDirectory(prefix="ryo-component-timing-") as tmp:
        reference = Path(tmp) / "reference"
        subprocess.run(
            ["git", "worktree", "add", "--quiet", "--detach", reference, commit],
            cwd=root,
            check=True,
        )
        try:
            yield reference
        finally:
            subprocess.run(
                ["git", "worktree", "remove", "--force", reference],
                cwd=root,
                check=True,
            )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    refs = parser.add_mutually_exclusive_group()
    refs.add_argument(
        "--base", help="Git revision; defaults to the PR base or previous push"
    )
    refs.add_argument("--reference", type=Path, help="Existing baseline checkout")
    parser.add_argument("--package")
    parser.add_argument("--case")
    parser.add_argument(
        "--target-root",
        type=Path,
        help="Persistent directory for both optimized builds",
    )
    args = parser.parse_args()
    if args.case and not args.package:
        parser.error("--case requires --package")
    root = Path(__file__).resolve().parents[3]
    target = (
        args.target_root
        or Path(os.environ.get("CARGO_TARGET_DIR", root / "target"))
        / "component-timing"
    ).resolve()
    if args.reference:
        return run(args.reference.resolve(), root, target, args.package, args.case)
    revision = args.base or base_revision()
    if (
        not args.package
        and not args.case
        and not has_timing_input_changes(root, revision)
    ):
        print(f"SKIP: no ryo component timing inputs changed since {revision}.")
        return 0
    with checkout(root, revision) as reference:
        return run(reference, root, target, args.package, args.case)


if __name__ == "__main__":
    raise SystemExit(main())
