"""The `changes` job's use case: strictly product-scoped PR selection.

A pull request checks ONLY the products its diff touches (plus any product that locally builds against or targets a touched
product). Editing `projects/ryo/...` or a product-owned path outside `projects/` (such as `tools/perf/e2e-gate/...` for `ryo`)
checks ONLY that product; editing `README.md`, skills, or other `ROOT_ONLY` files checks ZERO products (`products = ()`,
`perf_products = ()`, `skips = DECIDED`). Editing a `SHARED` path (workflows, `ci/`, general `tools/` such as `tools/install.py`,
`tools/lints/`, `tools/perf/instrumentation/`, `tools/perf/runners/`, `.cargo/`, `rust-toolchain.toml`, `tastemaker/`,
`tastemaker.toml`, `tastemaker.lock`, `asymptote.toml`, etc.) fans out to all products.
A push to `main` checks every product; a `workflow_dispatch` checks the single named product.
"""

from __future__ import annotations

import dataclasses
import typing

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
# Every job in check.yml decided by the changed products.
DECIDED = ("check-lint", "check-clippy", "check-test", "check-perf")
# Products that declare a dedicated `pr-perf` / `pr-perf-main` suite for `check-perf`.
PERF_PRODUCTS = ("ryo",)


class Refused(Exception):
    """A request the job cannot run, said before any product is named."""


@dataclasses.dataclass(frozen=True)
class Request:
    """What one run of the job is asked to decide: the event that started the run, a hand run's product, and the PR's base branch."""

    event: str
    product: str
    base: str = ""


@dataclasses.dataclass(frozen=True)
class Plan:
    """What the run checks: the products `check-lint`/`check-clippy`/`check-test` run, the perf products `check-perf` runs,
    and the decided jobs left with nothing to run."""

    products: tuple[str, ...]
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


class UseCase:
    """The job, over the ports its composition supplies."""

    def __init__(self, diff: Diff, builds: Builds, manifest: Manifest) -> None:
        self.diff = diff
        self.builds = builds
        self.manifest = manifest

    def run(self, request: Request) -> Plan:
        """What the run `request` describes checks."""
        if request.event == "pull_request":
            paths = self.diff.paths(request.base)
            places = [place(path) for path in paths]
            if any(shared(path) for path in paths):
                touched = set(PRODUCTS)
            else:
                touched = self.readers({each for each in places if each is not None})
            products = tuple(product for product in PRODUCTS if product in touched)
        elif request.event == "push":
            products = PRODUCTS
        elif request.event == "workflow_dispatch":
            if request.product not in PRODUCTS:
                raise Refused(f"{request.product!r} is not a product: {', '.join(PRODUCTS)}")
            products = (request.product,)
        else:
            raise Refused(f"{request.event} starts no check")
        perf_products = tuple(product for product in products if product in PERF_PRODUCTS)
        skips = tuple(
            job
            for job in DECIDED
            if (not perf_products if job == "check-perf" else not products)
        )
        return Plan(products, perf_products, skips)

    def readers(self, changed: set[str]) -> set[str]:
        """The products `changed` and every product that locally reads one of them, directly or through another."""
        reads = {product: self.builds.built_on(product) | self.manifest.named(product) for product in PRODUCTS}
        checked = set(changed)
        while grown := {product for product in PRODUCTS if product not in checked and reads[product] & checked}:
            checked |= grown
        return checked
