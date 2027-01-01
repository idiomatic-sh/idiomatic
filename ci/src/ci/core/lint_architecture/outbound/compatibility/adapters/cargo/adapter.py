"""The `sdk-api` tool of a product: the public API of its SDK crate, what it leaks, what it records and what it breaks, run from
the product's directory.

    uv run --project ../../ci --locked ci lint_architecture compatibility

The SDK(s) are named by `[workspace.metadata.api]` (`package` or `[[workspace.metadata.api.packages]]`) of the `Cargo.toml` in
the current directory; a product that names none passes.
The SDK is read with all its features, the test-support `fixtures` feature included, so no feature widens the surface unrecorded;
see `check`.
The rustdoc JSON (written by the pinned nightly, `doc(hidden)` items included) must reach no type of an internal crate, `cargo public-api` must print the listing
the product records, and `cargo semver-checks` must find nothing broken against the SDK's baseline (when a prior release tag exists
and includes that package). The baseline is the product's newest release tag merged into the checkout, by version: the workspace as
it was released, read from the repository's own tags.
"""

from __future__ import annotations

import difflib
import hashlib
import json
import os
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
from pathlib import Path

from ci.core.lint_architecture.domain.requests.types import Compatibility

from ...errors import CompatibilityError
from ...interface import CompatibilityOutboundPort

# The one trait implementation allowed to name an internal crate's type: `From<Language> for LanguageConnection`, which the command line
# and the tests of the products compose the engine with. It is `doc(hidden)` and stays public because the SDK's composition and the
# command line's registry (generated from the `languages` template) both build the engine's language connections through it.
ALLOWED_IMPLS = ("ryo_core::outbound::language::adapters::use_case::connection::LanguageConnection",)


def toplevel(directory: Path) -> Path:
    """The top level of the repository `directory` is in, asked of git without the variables a git hook exports (`GIT_DIR`, ...):
    with `GIT_DIR` and no `GIT_WORK_TREE` git answers the current directory, so a check run by the hook would find its own
    directory the repository's top."""
    clean = {name: value for name, value in os.environ.items() if not name.startswith("GIT_")}
    shown = subprocess.run(
        ["git", "rev-parse", "--show-toplevel"],
        cwd=directory,
        check=True,
        capture_output=True,
        text=True,
        encoding="utf-8",
        env=clean,
    ).stdout
    return Path(shown.strip())


def settings(manifest: Path) -> dict:
    """The `[workspace.metadata.api]` of a product's workspace: the `nightly` toolchain that writes rustdoc's JSON and either a
    single SDK (`package`, `library`, `listing`, optional `allow`) or a `packages` list of those entries."""
    if not manifest.is_file():
        return {}
    return tomllib.loads(manifest.read_text()).get("workspace", {}).get("metadata", {}).get("api", {})


def configured_packages(api: dict) -> tuple[str, list[dict]]:
    """Validate `[workspace.metadata.api]` and return `(nightly, specs)` or `("", [])` when no SDK is configured."""
    if not api or set(api) == {"nightly"}:
        return "", []
    has_single = "package" in api
    has_multi = "packages" in api
    if has_single and has_multi:
        raise RuntimeError("[workspace.metadata.api] cannot declare both `package` and `packages`")
    if not has_single and not has_multi:
        extra = sorted(key for key in api if key != "nightly")
        raise RuntimeError(
            f"[workspace.metadata.api] declares {', '.join(extra)} without `package` or `packages`; refusing to silently skip sdk-api"
        )
    nightly = api.get("nightly")
    if not isinstance(nightly, str) or not nightly:
        raise RuntimeError("[workspace.metadata.api] must declare a non-empty `nightly` toolchain pin")
    if has_multi:
        extra = sorted(key for key in api if key not in {"nightly", "packages"})
        if extra:
            raise RuntimeError(
                f"[workspace.metadata.api] declares {', '.join(extra)} alongside `packages`; put per-SDK fields under `[[workspace.metadata.api.packages]]`"
            )
        raw_entries = api["packages"]
        if not isinstance(raw_entries, list) or not raw_entries:
            raise RuntimeError("[workspace.metadata.api] `packages` must be a non-empty list")
    else:
        extra = sorted(
            key for key in api if key not in {"nightly", "package", "library", "listing", "allow", "allow_impl_bounds"}
        )
        if extra:
            raise RuntimeError(f"[workspace.metadata.api] declares unknown key(s): {', '.join(extra)}")
        raw_entries = [{key: value for key, value in api.items() if key != "nightly"}]

    specs: list[dict] = []
    seen: set[str] = set()
    allowed_entry_keys = {"package", "library", "listing", "allow", "allow_impl_bounds"}
    for index, entry in enumerate(raw_entries):
        if not isinstance(entry, dict):
            raise TypeError(f"[workspace.metadata.api] entry #{index + 1} must be a table")
        unknown = sorted(key for key in entry if key not in allowed_entry_keys)
        if unknown:
            raise RuntimeError(
                f"[workspace.metadata.api] entry #{index + 1} declares unknown key(s): {', '.join(unknown)}"
            )
        for required in ("package", "library", "listing"):
            value = entry.get(required)
            if not isinstance(value, str) or not value:
                raise RuntimeError(f"[workspace.metadata.api] entry #{index + 1} must declare a non-empty `{required}`")
        allow = entry.get("allow", [])
        if not isinstance(allow, list) or any(not isinstance(item, str) for item in allow):
            raise RuntimeError(f"[workspace.metadata.api] entry `{entry['package']}` `allow` must be a list of strings")
        allow_impl_bounds = entry.get("allow_impl_bounds", [])
        if not isinstance(allow_impl_bounds, list) or any(not isinstance(item, str) for item in allow_impl_bounds):
            raise RuntimeError(
                f"[workspace.metadata.api] entry `{entry['package']}` `allow_impl_bounds` must be a list of strings"
            )
        if entry["package"] in seen:
            raise RuntimeError(f"[workspace.metadata.api] declares duplicate package `{entry['package']}`")
        seen.add(entry["package"])
        specs.append(
            {
                "package": entry["package"],
                "library": entry["library"],
                "listing": entry["listing"],
                "allow": list(allow),
                "allow_impl_bounds": list(allow_impl_bounds),
            }
        )
    return nightly, specs


def baseline(root: Path, product: str) -> str | None:
    """The release `product`'s SDK is checked against: its newest tag merged into the checkout at `root`, by version order, so
    `v0.1.10` follows `v0.1.4` and a tag on another branch is never compared with. Returns `None` when `product` has no released
    tag yet."""
    from ci.kernel.products.domain.types import tag

    listed = subprocess.run(
        ["git", "tag", "--list", tag(product, "*"), "--merged", "HEAD", "--sort=-v:refname"],
        cwd=root,
        check=True,
        capture_output=True,
        text=True,
        encoding="utf-8",
    ).stdout.split()
    return listed[0] if listed else None


def baseline_packages(root: Path) -> set[str]:
    """Package names declared in `[package]` manifests inside an extracted baseline workspace."""
    names: set[str] = set()
    for manifest in root.rglob("Cargo.toml"):
        try:
            parsed = tomllib.loads(manifest.read_text(encoding="utf-8"))
        except (OSError, tomllib.TOMLDecodeError):
            continue
        package = parsed.get("package")
        if isinstance(package, dict):
            name = package.get("name")
            if isinstance(name, str) and name:
                names.add(name)
    return names


def release_workspace(root: Path, revision: str, workspace: str) -> str:
    """Use the workspace directory from the actual tagged tree, including releases before the projects/ move."""
    old = f"crates/{Path(workspace).name}"
    manifests = subprocess.run(
        ["git", "ls-tree", "--name-only", revision, "--", f"{workspace}/Cargo.toml", f"{old}/Cargo.toml"],
        cwd=root,
        check=True,
        capture_output=True,
        text=True,
        encoding="utf-8",
    ).stdout.splitlines()
    if len(manifests) != 1:
        raise RuntimeError(f"expected one workspace manifest for {workspace} at {revision}, found {manifests}")
    return Path(manifests[0]).parent.as_posix()


def allowed_impl(document: dict, impl: dict, leaked: str) -> bool:
    """Whether `impl` is one listed in `ALLOWED_IMPLS`: an implementation for the listed internal type, whose type is the one leaked."""
    paths = document["paths"]
    target = ((impl.get("for") or {}).get("resolved_path") or {}).get("id")
    if str(target) not in paths:
        return False
    implemented_for = "::".join(paths[str(target)]["path"])
    return leaked == implemented_for and implemented_for in ALLOWED_IMPLS


def internal_crates(
    metadata: dict,
    package: str,
    *,
    public_packages: set[str] | frozenset[str] = frozenset(),
) -> tuple[str, ...]:
    """The crates a product's SDK wraps: every non-SDK workspace member the SDK reaches through normal dependencies in
    `cargo metadata`'s resolve graph, directly or through another member (including through a sibling public SDK), by its library's
    name. No type defined in one of them may be reachable from the SDK's public API, whether the SDK names it or a member it depends
    on re-exports it; a member the SDK comes to reach is held to that at once, with no list to keep."""
    members = set(metadata["workspace_members"])
    packages = {each["id"]: each for each in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    start = next(each["id"] for each in metadata["packages"] if each["name"] == package and each["id"] in members)
    reached, pending = set(), [start]
    while pending:
        for dependency in nodes[pending.pop()]["deps"]:
            normal = any(kind["kind"] is None for kind in dependency["dep_kinds"])
            if dependency["pkg"] in members and normal and dependency["pkg"] not in reached:
                reached.add(dependency["pkg"])
                pending.append(dependency["pkg"])
    return tuple(
        sorted(
            target["name"]
            for each in reached
            if packages[each]["name"] not in public_packages
            for target in packages[each]["targets"]
            if "lib" in target["kind"]
        )
    )


def leaks(
    document: dict,
    allowed: list[str],
    internal: tuple[str, ...],
    *,
    allow_impl_bounds: list[str] | tuple[str, ...] = (),
) -> list[str]:
    """The public items of the crate in rustdoc's JSON `document`, `doc(hidden)` ones included, that name a type defined in an
    internal crate, each as `<path of the item> -> <path of the type>`, except the items whose path starts with an allowed one
    and the types the crate itself re-exports from an allowed module. A method's path is its type's, then its name."""
    external = {int(key): value["name"] for key, value in document["external_crates"].items()}
    paths = document["paths"]

    def found(node: object, into: set[int]) -> None:
        if isinstance(node, dict):
            for key, value in node.items():
                if key == "id" and isinstance(value, int):
                    into.add(value)
                else:
                    found(value, into)
        elif isinstance(node, list):
            for value in node:
                found(value, into)

    # Where each item sits: the path of the module that lists it.
    parents: dict[str, str] = {}
    for key, item in document["index"].items():
        if "module" in item["inner"] and key in paths:
            for child in item["inner"]["module"]["items"]:
                parents[str(child)] = "::".join(paths[key]["path"])
    # Where each method sits: the path of the type its impl is for. An allowed path names a module's contract, not what a method of
    # one of its types hands out: a method is held to the surface whatever its type.
    methods: set[str] = set()
    for item in document["index"].values():
        target = ((item["inner"].get("impl") or {}).get("for") or {}).get("resolved_path") or {}
        if str(target.get("id")) in paths:
            for child in item["inner"]["impl"]["items"]:
                parents[str(child)] = "::".join(paths[str(target["id"])]["path"])
                methods.add(str(child))
    # The types an allowed module re-exports are the SDK's own surface, wherever they are named.
    surface = {
        (item["inner"]["use"] or {}).get("id")
        for key, item in document["index"].items()
        if "use" in item["inner"] and any(parents.get(key, "").startswith(prefix) for prefix in allowed)
    }
    leaked = []
    for key, item in document["index"].items():
        # An impl block has no visibility of its own: it is public API when it is not synthetic or blanket, so its trait and type are
        # held to the surface too.
        impl = item["inner"].get("impl")
        if impl is not None:
            if item.get("crate_id") != 0 or impl.get("is_synthetic") or impl.get("blanket_impl"):
                continue
        elif item.get("crate_id") != 0 or item.get("visibility") != "public":
            continue
        named: set[int] = set()
        found(item["inner"], named)
        if key in paths:
            where = "::".join(paths[key]["path"])
        elif key in parents:
            where = f"{parents[key]}::{item.get('name') or (item['inner'].get('use') or {}).get('name')}"
        else:
            where = item.get("name") or "an impl"
        if key not in methods and any(where.startswith(prefix) for prefix in allowed):
            continue
        for target in sorted(named - surface):
            entry = paths.get(str(target))
            if (
                entry
                and entry["crate_id"] != 0
                and external.get(entry["crate_id"], "").replace("idiomatic_sh_", "") in internal
            ):
                leaked_path = "::".join(entry["path"])
                if impl is not None and (allowed_impl(document, impl, leaked_path) or leaked_path in allow_impl_bounds):
                    continue
                leaked.append(f"{where} -> {leaked_path}")
    return sorted(set(leaked))


def clear_evidence(evidence: Path) -> None:
    """Remove any stale comparison files or per-package evidence directories from a prior run."""
    if not evidence.exists():
        return
    for entry in evidence.iterdir():
        if entry.is_dir():
            shutil.rmtree(entry)
        else:
            entry.unlink(missing_ok=True)


def check(directory: Path) -> None:
    """Holds every SDK of the product in `directory` to its recorded public API: no leak of an internal crate's type, the recorded
    listing, and no semver break against the baseline (when a prior release tag exists). Passes when the product names no SDK."""
    api = settings(directory / "Cargo.toml")
    evidence = directory / "target/sdk-api"
    # Only this check owns `target/sdk-api`. Never publish a previous run's comparison after an earlier tool failure.
    clear_evidence(evidence)
    nightly, specs = configured_packages(api)
    if not specs:
        return
    root = toplevel(directory)
    workspace = directory.resolve().relative_to(root.resolve()).as_posix()
    public_packages = frozenset(spec["package"] for spec in specs)
    metadata: dict | None = None

    for spec in specs:
        package = spec["package"]
        # All features: a feature-gated item is public API to whoever switches its feature on, so the leaks and the listing are read
        # with every feature, `fixtures` included. `fixtures` is test support (tokio's `test-util` is the same practice) and may change
        # without notice, so semver is checked on the default features alone, the surface a shipped build compiles; what keeps
        # `fixtures` out of a shipped build is Tastemaker's `fixtures-feature` rules (the crate spec's and the language spec's, and
        # `workspace-fixtures-feature` for `[workspace.dependencies]`).
        subprocess.run(
            [
                "cargo",
                f"+{nightly}",
                "rustdoc",
                "--lib",
                "-p",
                package,
                "--all-features",
                "--",
                "-Z",
                "unstable-options",
                "--output-format",
                "json",
                "--document-hidden-items",
            ],
            cwd=directory,
            check=True,
        )
        if metadata is None:
            metadata = json.loads(
                subprocess.run(
                    ["cargo", "metadata", "--format-version", "1", "--locked"],
                    cwd=directory,
                    check=True,
                    capture_output=True,
                    text=True,
                    encoding="utf-8",
                ).stdout
            )
        target = Path(metadata["target_directory"])
        document = json.loads((target / "doc" / f"{spec['library']}.json").read_text())
        found = leaks(
            document,
            spec["allow"],
            internal_crates(metadata, package, public_packages=public_packages),
            allow_impl_bounds=spec["allow_impl_bounds"],
        )
        if found:
            raise RuntimeError(
                f"the SDK `{package}` public API reaches an internal crate's type:\n  " + "\n  ".join(found)
            )
        listing = subprocess.run(
            ["cargo", f"+{nightly}", "public-api", "-ss", "-p", package, "--all-features"],
            cwd=directory,
            check=True,
            capture_output=True,
            text=True,
            encoding="utf-8",
        ).stdout
        recorded = (directory / spec["listing"]).read_text(encoding="utf-8")
        package_evidence = evidence if len(specs) == 1 else evidence / package
        package_evidence.mkdir(parents=True, exist_ok=True)
        (package_evidence / "actual.txt").write_text(listing, encoding="utf-8", newline="\n")
        (package_evidence / "recorded.txt").write_text(recorded, encoding="utf-8", newline="\n")
        difference = "".join(
            difflib.unified_diff(
                recorded.splitlines(keepends=True),
                listing.splitlines(keepends=True),
                fromfile=spec["listing"],
                tofile="generated public API",
            )
        )
        (package_evidence / "diff.txt").write_text(difference, encoding="utf-8", newline="\n")
        (package_evidence / "metadata.json").write_text(
            json.dumps(
                {
                    "package": package,
                    "nightly": nightly,
                    "listing": spec["listing"],
                    "comparison": "match" if listing == recorded else "mismatch",
                    "source_commit": os.environ.get("GITHUB_SHA"),
                    "run_id": os.environ.get("GITHUB_RUN_ID"),
                    "run_attempt": os.environ.get("GITHUB_RUN_ATTEMPT"),
                    "recorded_sha256": hashlib.sha256(recorded.encode("utf-8")).hexdigest(),
                    "actual_sha256": hashlib.sha256(listing.encode("utf-8")).hexdigest(),
                },
                indent=2,
            )
            + "\n",
            encoding="utf-8",
            newline="\n",
        )
        if listing != recorded:
            raise RuntimeError(
                f"the SDK's public API is not the one recorded in {spec['listing']}: record it with `cargo +{nightly} public-api -ss -p {package} --all-features` after the change is meant; comparison evidence: {package_evidence}"
            )

    revision = baseline(root, Path(workspace).name)
    if revision is None:
        return

    assert metadata is not None
    # The baseline is the workspace as it was at its newest release tag, without its asset folder (`tastemaker/`, named `canonical/`
    # in a baseline from before the product was renamed): the fixture crates in it may
    # carry the SDK's own name, which semver-checks cannot tell from the SDK when it finds a package by name in a clone.
    with tempfile.TemporaryDirectory(prefix="baseline-") as scratch:
        archive, tree = Path(scratch) / "baseline.tar", Path(scratch) / "tree"
        recorded_workspace = release_workspace(root, revision, workspace)
        archive_paths = [recorded_workspace]
        has_tools_perf = subprocess.run(
            ["git", "ls-tree", "--name-only", revision, "--", "tools/perf"],
            cwd=root,
            check=True,
            capture_output=True,
            text=True,
            encoding="utf-8",
        ).stdout.splitlines()
        if "tools/perf" in has_tools_perf:
            archive_paths.append("tools/perf")
        subprocess.run(
            ["git", "archive", "--format=tar", "-o", str(archive), revision, *archive_paths], cwd=root, check=True
        )
        with tarfile.open(archive) as tar:
            tar.extractall(
                tree,
                members=[
                    each
                    for each in tar
                    if not each.name.startswith(
                        (f"{recorded_workspace}/tastemaker/", f"{recorded_workspace}/canonical/")
                    )
                ],
                filter="data",
            )
        baseline_dir = tree / recorded_workspace
        present = baseline_packages(baseline_dir)
        for spec in specs:
            package = spec["package"]
            if present and package not in present:
                continue
            # The SDK's own manifest, from the workspace's metadata: semver-checks otherwise finds a package by name anywhere
            # beneath the directory, a fixture crate of the same name included.
            manifest = next(
                each["manifest_path"]
                for each in metadata["packages"]
                if each["name"] == package and each["id"] in metadata["workspace_members"]
            )
            subprocess.run(
                [
                    "cargo",
                    "semver-checks",
                    "--manifest-path",
                    manifest,
                    "-p",
                    package,
                    "--baseline-root",
                    str(baseline_dir),
                ],
                cwd=directory,
                check=True,
            )


class CargoAdapter(CompatibilityOutboundPort):
    def run(self, request: Compatibility) -> int:
        try:
            check(Path.cwd())
            return 0
        except OSError as error:
            raise CompatibilityError("Could not run compatibility") from error
