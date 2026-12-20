"""Select changed products, their local readers and affected crates for the merge gate.

Shared definitions lint every product and run Tastemaker's full suite.
"""

from __future__ import annotations

import dataclasses
import typing
from collections import deque

from ci.tag.use_case import PRODUCTS

if typing.TYPE_CHECKING:
    from ci.changes.builds.interface import Builds
    from ci.changes.diff.interface import Diff
    from ci.changes.manifest.interface import Manifest
    from ci.groups.manifest.interface import Manifest as Groups

# Shared by default. Root-only CI paths and product-owned tools are listed below.
# The root asymptote.toml pins the CLI that tools/install.py installs for product jobs.
SHARED = (
    ".github",
    "ci",
    "tools",
    "rust-toolchain.toml",
    ".cargo",
    ".vale",
    ".vale.ini",
    "clippy.toml",
    "rustfmt.toml",
    "tastemaker",
    "tastemaker.toml",
    "tastemaker.lock",
    "asymptote.toml",
    ".gitattributes",
    ".gitignore",
)
# Root checks own repository documents and repository-only linter configs.
# Every pull request runs `root` and `pull-request`, which check these without triggering product Rust builds.
ROOT_ONLY = (
    "AGENTS.md",
    "CLAUDE.md",
    ".agents",
    "README.md",
    "LICENSE",
    "_typos.toml",
    "taplo.toml",
    ".yamllint.yaml",
    ".editorconfig",
    ".editorconfig-checker.json",
    ".betterleaks.toml",
    "cz.toml",
)

# Root-only directories: any file nested beneath one of these routes cleanly to root-only checks without product fan-out.
ROOT_ONLY_DIRS = (".agents", "docs")
# Root checks cover these release/nightly CI jobs, workflow tests and workflows without running product builds.
# Keep trailing slashes on directories and match files exactly so new CI paths stay shared by default.
# Keep `ci/groups/` (feeds `ci/changes/composition.py`) and `ci/tag/` (feeds `PRODUCTS` and `sdk_api.py`) shared.
ROOT_ONLY_CI_PREFIXES = ("ci/dispatch/", "ci/release/")
ROOT_ONLY_CI_FILES = frozenset({
    "ci/workflows_test.py",
    ".github/actionlint.yaml",
    ".github/workflows/nightly.yml",
    ".github/workflows/release.yml",
})
# Product-owned prefixes outside `projects/<product>/`: these route strictly to their owning product instead of `SHARED`.
# General `tools/` paths (`tools/install.py`, `tools/lints/`, `tools/perf/instrumentation/`, `tools/perf/runners/`) remain `SHARED`.
PRODUCT_SCOPED_PREFIXES = (("tools/perf/e2e-gate/", "ryo"),)
BUILD_JOBS = ("check-dylint", "check-cross-os", "check-coverage", "check-gates", "check-tests", "check-msrv")
DECIDED = ("check-lint", *BUILD_JOBS, "crate", "check-perf")
# Products that declare a dedicated project-level `pr-perf` / `pr-perf-main` suite for `check-perf`.
PERF_PRODUCTS = ("ryo",)
# Workspace-root non-code filenames that never affect Rust crate builds or tests.
NON_CODE_FILENAMES = frozenset({"LICENSE", "CHANGELOG.md"})


class Refused(Exception):
    """A request the job cannot run, said before any product is named."""


@dataclasses.dataclass(frozen=True)
class Request:
    """What one run of the job is asked to decide: the event that started the run, a hand run's product, and the PR's base branch."""

    event: str
    product: str
    base: str = ""


@dataclasses.dataclass(frozen=True)
class CrateTarget:
    """One affected crate within a product, matching `--groups crate/<crate>` in `projects/<product>/asymptote.toml`."""

    product: str
    crate: str


@dataclasses.dataclass(frozen=True)
class Plan:
    """The affected inputs and the only jobs allowed to skip."""

    products: tuple[str, ...]
    crates: tuple[CrateTarget, ...]
    perf_products: tuple[str, ...]
    skips: tuple[str, ...]
    lint_only: tuple[str, ...] = ()
    # Ratchet locks select only their owners for crate shards, but require workspace checks.
    lock_products: frozenset[str] = frozenset()
    coverage_only: tuple[CrateTarget, ...] = ()

    @property
    def coverage_crates(self) -> tuple[CrateTarget, ...]:
        return self.crates + self.coverage_only

    @property
    def lint_products(self) -> tuple[str, ...]:
        """Include lint-only consumers without adding them to the verified products."""
        return self.products + self.lint_only

    def shards(self) -> list[dict[str, str]]:
        """One independent Linux job per affected crate."""
        return [{"product": item.product, "groups": f"crate/{item.crate}"} for item in self.crates]


def documentation(path: str) -> bool:
    """Exclude prose only. Product READMEs, sample inputs and fixtures have executable proofs."""
    parts = path.split("/")
    if parts[0] == "tastemaker":
        return parts[-1] == "CHANGELOG.md"
    if parts[0] == "projects" and len(parts) >= 3 and parts[1] in PRODUCTS:
        return "/".join(parts[2:]) in NON_CODE_FILENAMES or (parts[2] == "docs" and path.endswith(".md"))
    return path.startswith("tools/perf/e2e-gate/") and path.endswith(".md")


def owned_product(path: str) -> str | None:
    """The single product owning `path` outside `projects/`, or None when `path` is not product-scoped there."""
    for prefix, product in PRODUCT_SCOPED_PREFIXES:
        if path.startswith(prefix):
            return product
    return None


def place(path: str) -> str | None:
    """Where `path`, written from the repository's top, lies: the product whose directory or scoped prefix holds it, or None
    for a path outside every product's scope, shared or not (`shared` tells them apart)."""
    if owned := owned_product(path):
        return owned
    top, _, rest = path.partition("/")
    if top == "projects":
        product = rest.partition("/")[0]
        if product in PRODUCTS and "/" in rest:
            return product
        raise Refused(f"{path} is in no product's directory: {', '.join(PRODUCTS)}")
    if top in SHARED or top in ROOT_ONLY_DIRS or (top in ROOT_ONLY and not rest):
        return None
    raise Refused(f"{path} is neither shared nor the root's alone: name it in SHARED or ROOT_ONLY of ci/changes/use_case.py")


def shared(path: str) -> bool:
    """Whether every product's check reads `path`."""
    return (
        path.partition("/")[0] in SHARED
        and owned_product(path) is None
        and not path.startswith(ROOT_ONLY_CI_PREFIXES)
        and path not in ROOT_ONLY_CI_FILES
    )


def _reverse_closure(starts: set[str], rdeps: dict[str, frozenset[str]]) -> set[str]:
    visited = set(starts)
    queue: deque[str] = deque(visited)
    while queue:
        current = queue.popleft()
        for dependent in rdeps.get(current, ()):
            if dependent not in visited:
                visited.add(dependent)
                queue.append(dependent)
    return visited


def _match_prefix(path: str, candidates: list[tuple[str, tuple[str, ...]]]) -> tuple[str, ...] | None:
    for directory, owners in candidates:
        if path == directory or path.startswith(f"{directory}/"):
            return owners
    return None


class UseCase:
    """The job, over the ports its composition supplies."""

    def __init__(self, diff: Diff, builds: Builds, manifest: Manifest, groups: Groups) -> None:
        self.diff = diff
        self.builds = builds
        self.manifest = manifest
        self.groups = groups

    def run(self, request: Request) -> Plan:
        """What the run `request` describes checks."""
        paths: tuple[str, ...] = ()
        lint: set[str] = set()
        full_checks: set[str] = set()
        directly_touched: set[str] = set()
        lock_products: set[str] = set()
        operation_locks: set[str] = set()
        reads = {product: self.builds.built_on(product) | self.manifest.named(product) for product in PRODUCTS}
        if request.event == "pull_request":
            code = []
            for path in self.diff.paths(request.base):
                owner = place(path)
                if documentation(path):
                    if owner and path.startswith("projects/"):
                        lint.add(owner)
                    continue
                if owner:
                    directly_touched.add(owner)
                    if path.endswith(".lock"):
                        lock_products.add(owner)
                        if path.startswith(f"projects/{owner}/.asymptote/operations/"):
                            operation_locks.add(owner)
                            continue
                elif path.startswith("tastemaker/"):
                    # Every product runs tm check. Only Tastemaker executes scaffold replays and the memory benchmark.
                    lint.update(PRODUCTS)
                    full_checks.add("tastemaker")
                elif shared(path):
                    full_checks.update(PRODUCTS)
                code.append(path)
            paths = tuple(code)
            touched = full_checks | self.readers(directly_touched, reads)
            products = tuple(product for product in PRODUCTS if product in touched)
        elif request.event == "workflow_dispatch":
            if request.product not in PRODUCTS:
                raise Refused(f"{request.product!r} is not a product: {', '.join(PRODUCTS)}")
            products = (request.product,)
        else:
            raise Refused(f"{request.event} starts no check")

        crates: list[CrateTarget] = []
        coverage_only: list[CrateTarget] = []
        selected_products = set(products)
        for product in products:
            pulled_by_reader = bool(reads[product] & selected_products)
            if product in full_checks or product not in directly_touched or pulled_by_reader:
                crates.extend(CrateTarget(product, short) for short, _ in self.manifest.crates(product))
            else:
                owners = self.manifest.lock_crates(product) if product in operation_locks else frozenset()
                affected = self.affected_crates(product, paths, owners)
                crates.extend(affected)
                if product in operation_locks:
                    coverage = self.manifest.lock_crates(product, "coverage") - {item.crate for item in affected}
                    coverage_only.extend(CrateTarget(product, short) for short in sorted(coverage))

        perf_products = tuple(product for product in products if product in PERF_PRODUCTS)
        lint_only = tuple(product for product in PRODUCTS if product in lint and product not in selected_products)
        skips = [] if products or lint_only else ["check-lint"]
        if not products:
            skips.extend(BUILD_JOBS)
        elif not crates:
            skips.append("check-cross-os")
            if not coverage_only:
                skips.append("check-coverage")
        if not crates:
            skips.append("crate")
        if not perf_products:
            skips.append("check-perf")
        return Plan(products, tuple(crates), perf_products, tuple(skips), lint_only, frozenset(lock_products), tuple(coverage_only))

    def crate_rows(self, plan: Plan) -> list[dict[str, str | bool]]:
        """Choose one cache writer per product and macOS tool profile."""
        packages = {product: dict(self.manifest.crates(product)) for product in plan.products}
        api = {product: self.groups.api_package(product) for product in plan.products}
        seen_products = set()
        seen_profiles = set()
        rows = []
        for item, shard in zip(plan.crates, plan.shards(), strict=True):
            package = packages[item.product][item.crate]
            macos = "cross-os,api" if package == api[item.product] else "cross-os"
            profile = (item.product, macos)
            rows.append({
                **shard,
                "package": package,
                "macos_groups": macos,
                "first": item.product not in seen_products,
                "macos_writer": profile not in seen_profiles,
            })
            seen_products.add(item.product)
            seen_profiles.add(profile)
        return rows

    def coverage_rows(self, plan: Plan) -> list[dict[str, str | bool]]:
        """Include lock owners and choose the first coverage job per product to save the cache."""
        packages = {product: dict(self.manifest.crates(product)) for product in plan.products}
        seen = set()
        rows = []
        for item in plan.coverage_crates:
            rows.append({
                "product": item.product,
                "package": packages[item.product][item.crate],
                "coverage_group": f"coverage/{item.crate}",
                "first": item.product not in seen,
            })
            seen.add(item.product)
        return rows

    def workspace_rows(self, plan: Plan) -> list[dict[str, str]]:
        """Scope Cargo to a strict subset for release gates while keeping MSRV workspace-wide."""
        rows = []
        for product in plan.products:
            declared = dict(self.manifest.crates(product))
            affected = [item.crate for item in plan.crates if item.product == product]
            packages = []
            if product not in plan.lock_products and len(affected) < len(declared):
                packages = [declared[crate] for crate in affected]
            rows.append({
                "product": product,
                "msrv": self.builds.msrv(product),
                "packages": ",".join(packages),
            })
        return rows

    def release_test_rows(self, plan: Plan) -> list[dict[str, str]]:
        """Run independent Linux suites in parallel, leaving crate-owned memory proofs on their shards."""
        rows = []
        for product in plan.products:
            suites = ["linux-check", "smoke"]
            memory = set(self.groups.tools(product, "memory"))
            for item in plan.crates:
                if not memory:
                    break
                if item.product == product:
                    memory.difference_update(self.groups.tools(product, f"crate/{item.crate}"))
            if memory:
                suites.append("memory")
            if self.groups.tools(product, "python-release"):
                suites.append("python-release")
            rows.extend({"product": product, "suite": suite} for suite in suites)
        return rows

    def affected_crates(self, product: str, paths: tuple[str, ...], extra_shorts: frozenset[str]) -> tuple[CrateTarget, ...]:
        """The crates of `product` affected by `paths`, closed over Cargo's reverse-dependency graph."""
        declared = self.manifest.crates(product)
        if not declared:
            return ()
        graph = self.builds.crate_graph(product)
        candidates: list[tuple[str, tuple[str, ...]]] = [
            *((directory, (pkg,)) for pkg, directory in graph.members.items()),
            *((directory, tuple(sorted(owners))) for directory, owners in graph.external_rdeps.items()),
        ]
        candidates.sort(key=lambda item: len(item[0]), reverse=True)

        prefix = f"projects/{product}/"
        direct_pkgs: set[str] = set()
        for path in paths:
            matched = _match_prefix(path, candidates)
            if matched is not None:
                direct_pkgs.update(matched)
                continue
            if path.startswith(prefix):
                return tuple(CrateTarget(product, short) for short, _ in declared)

        closure = _reverse_closure(direct_pkgs, graph.rdeps)
        return tuple(CrateTarget(product, short) for short, pkg in declared if pkg in closure or short in extra_shorts)

    @staticmethod
    def readers(changed: set[str], reads: dict[str, frozenset[str]]) -> set[str]:
        """The products `changed` and every product that locally reads one of them, directly or through another."""
        checked = set(changed)
        while grown := {product for product in PRODUCTS if product not in checked and reads[product] & checked}:
            checked |= grown
        return checked
