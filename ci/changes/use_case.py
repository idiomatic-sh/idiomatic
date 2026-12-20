"""The `changes` job's use case: product- and crate-scoped PR selection.

A pull request checks ONLY the products and crates its diff touches (closing over Cargo's reverse-dependency graph within each
product workspace, plus any product that locally builds against or targets a touched product). Editing `projects/ryo/crates/engine/...`
checks ONLY `ryo` and ONLY the affected crates (`engine`, `query`, `sdk`, `cli`); editing `README.md`, skills, or other `ROOT_ONLY`
files checks ZERO products (`products = ()`, `clippy_products = ()`, `crates = ()`, `perf_products = ()`, `skips = DECIDED`).
Editing a `SHARED` path (workflows, `ci/`, general `tools/`, `.cargo/`, `rust-toolchain.toml`, `tastemaker/`, `tastemaker.toml`,
`tastemaker.lock`, `asymptote.toml`, etc.) fans out to all products and all crates.
A push to `main` checks every product and every crate; a `workflow_dispatch` checks the single named product and all its crates.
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

# What every product's check reads outside `projects/`, each a top-level file or directory: a change to one checks every product.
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
# What no product's PR check reads: the root's skill directory, documents, and repository-only linter configs.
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
    ".gitleaks.toml",
    ".gitleaksignore",
    "cz.toml",
)

# Root-only directories: any file nested beneath one of these routes cleanly to root-only checks without product fan-out.
ROOT_ONLY_DIRS = (".agents",)
# Product-owned prefixes outside `projects/<product>/`: these route strictly to their owning product instead of `SHARED`.
# General `tools/` paths (`tools/install.py`, `tools/lints/`, `tools/perf/instrumentation/`, `tools/perf/runners/`) remain `SHARED`.
PRODUCT_SCOPED_PREFIXES = (("tools/perf/e2e-gate/", "ryo"),)
# Every job in check.yml decided by the changed products and crates.
DECIDED = ("check-lint", "check-clippy", "check-dylint", "crate", "check-perf")
# Products whose clippy stays at project level due to workspace SARIF ratchet locks (`ryo` runs `<crate>/clippy` per crate).
CLIPPY_PRODUCTS = ("tastemaker", "asymptote")
# Products currently gated by `check.yml`'s `check-dylint` (`ryo` will be added once its post-#1201 zero-dyn DI boundary lints are resolved).
DYLINT_PRODUCTS = ("tastemaker", "asymptote")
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
    """What the run checks: products for lint, products for workspace clippy, products for dylint, affected crates for per-crate
    checks, products for project-level perf, and the decided jobs left with nothing to run."""

    products: tuple[str, ...]
    clippy_products: tuple[str, ...]
    dylint_products: tuple[str, ...]
    crates: tuple[CrateTarget, ...]
    perf_products: tuple[str, ...]
    skips: tuple[str, ...]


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
    return owned_product(path) is None and path.partition("/")[0] in SHARED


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

    def __init__(self, diff: Diff, builds: Builds, manifest: Manifest) -> None:
        self.diff = diff
        self.builds = builds
        self.manifest = manifest

    def run(self, request: Request) -> Plan:
        """What the run `request` describes checks."""
        paths: tuple[str, ...] = ()
        is_shared = False
        directly_touched: set[str] = set()
        if request.event == "pull_request":
            paths = self.diff.paths(request.base)
            places = [place(path) for path in paths]
            is_shared = any(shared(path) for path in paths)
            if is_shared:
                touched = set(PRODUCTS)
            else:
                directly_touched = {each for each in places if each is not None}
                touched = self.readers(directly_touched)
            products = tuple(product for product in PRODUCTS if product in touched)
        elif request.event == "push":
            products = PRODUCTS
            is_shared = True
        elif request.event == "workflow_dispatch":
            if request.product not in PRODUCTS:
                raise Refused(f"{request.product!r} is not a product: {', '.join(PRODUCTS)}")
            products = (request.product,)
            is_shared = True
        else:
            raise Refused(f"{request.event} starts no check")

        crates: list[CrateTarget] = []
        reads = {product: self.builds.built_on(product) | self.manifest.named(product) for product in PRODUCTS}
        selected_products = set(products)
        for product in products:
            pulled_by_reader = bool(reads[product] & selected_products)
            if is_shared or product not in directly_touched or pulled_by_reader:
                crates.extend(CrateTarget(product, short) for short, _ in self.manifest.crates(product))
            else:
                crates.extend(self.affected_crates(product, paths))

        clippy_products = tuple(product for product in products if product in CLIPPY_PRODUCTS)
        dylint_products = tuple(product for product in products if product in DYLINT_PRODUCTS)
        perf_products = tuple(product for product in products if product in PERF_PRODUCTS)
        empty = {
            "check-lint": not products,
            "check-clippy": not clippy_products,
            "check-dylint": not dylint_products,
            "crate": not crates,
            "check-perf": not perf_products,
        }
        skips = tuple(job for job in DECIDED if empty[job])
        return Plan(products, clippy_products, dylint_products, tuple(crates), perf_products, skips)

    def affected_crates(self, product: str, paths: tuple[str, ...]) -> tuple[CrateTarget, ...]:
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
        extra_shorts: set[str] = set()
        for path in paths:
            matched = _match_prefix(path, candidates)
            if matched is not None:
                direct_pkgs.update(matched)
                continue
            if not path.startswith(prefix):
                continue
            rel = path.removeprefix(prefix)
            if rel.startswith(".asymptote/operations/") and rel.endswith(".lock"):
                extra_shorts.update(self.manifest.lock_crates(product))
            elif rel in NON_CODE_FILENAMES:
                continue
            else:
                return tuple(CrateTarget(product, short) for short, _ in declared)

        closure = _reverse_closure(direct_pkgs, graph.rdeps)
        return tuple(CrateTarget(product, short) for short, pkg in declared if pkg in closure or short in extra_shorts)

    def readers(self, changed: set[str]) -> set[str]:
        """The products `changed` and every product that locally reads one of them, directly or through another."""
        reads = {product: self.builds.built_on(product) | self.manifest.named(product) for product in PRODUCTS}
        checked = set(changed)
        while grown := {product for product in PRODUCTS if product not in checked and reads[product] & checked}:
            checked |= grown
        return checked
