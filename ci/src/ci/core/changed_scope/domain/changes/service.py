from collections import deque
from enum import IntEnum

from ci.core.changed_scope.domain.changes.errors import Refused
from ci.core.changed_scope.domain.changes.types import CrateTarget, Plan
from ci.kernel.products.domain.types import ARCHITECTURE_PRODUCT, PRODUCTS

FULL_CHECKS = (
    "tools",
    "rust-toolchain.toml",
    ".cargo",
    "clippy.toml",
    "rustfmt.toml",
    ".gitattributes",
    ".gitignore",
)
HARNESS = (".github", "ci", "tastemaker.toml", "asymptote.toml")
SHARED = (*FULL_CHECKS, *HARNESS, ARCHITECTURE_PRODUCT)
CAPABILITY_PREFIXES = (
    ("ci/src/ci/core/coverage/", "coverage"),
    ("ci/src/ci/cli/coverage/", "coverage"),
    ("ci/src/ci/core/lint_code/", "msrv"),
    ("ci/src/ci/cli/lint_code/", "msrv"),
    ("ci/src/ci/core/performance/", "performance"),
    ("ci/src/ci/cli/performance/", "performance"),
)

ROOT_ONLY = (
    ".vale.ini",
    "tastemaker.lock",
    "pytest.toml",
    "AGENTS.md",
    "CLAUDE.md",
    "README.md",
    "LICENSE",
    "_typos.toml",
    "taplo.toml",
    "ruff.toml",
    ".yamllint.yaml",
    ".editorconfig",
    ".editorconfig-checker.json",
    ".betterleaks.toml",
    "cz.toml",
)

ROOT_ONLY_DIRS = (".agents", ".vale")

ROOT_ONLY_CI_PREFIXES = (
    "ci/tests/",
    f"ci/{ARCHITECTURE_PRODUCT}/",
    "ci/src/ci/core/release/",
    "ci/src/ci/cli/release/",
)

ROOT_ONLY_CI_FILES = frozenset({"ci/tastemaker.toml", "ci/tastemaker.lock"})

ROOT_ONLY_WORKFLOW_FILES = frozenset({".github/workflows/nightly.yml", ".github/workflows/release.yml"})

PRODUCT_SCOPED_PREFIXES = (
    ("tools/perf/e2e-gate/", "ryo"),
    ("tools/perf/instrumentation/", "ryo"),
    ("tools/perf/runners/", "ryo"),
    (f"{ARCHITECTURE_PRODUCT}/benchmarks/", ARCHITECTURE_PRODUCT),
)

DECIDED = ("lint", "architecture", "cross-os", "coverage", "gates", "tests", "msrv", "crate", "performance")

PERF_PRODUCTS = ("ryo",)

NON_CODE_FILENAMES = frozenset({"LICENSE", "CHANGELOG.md"})


def documentation(path: str) -> bool:
    """Exclude prose only. Product READMEs, sample inputs and fixtures have executable proofs."""
    parts = path.split("/")
    if parts[0] == ARCHITECTURE_PRODUCT:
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


class Scope(IntEnum):
    """Shared verification breadth. Definition replays remain independent of canaries."""

    ROOT = 0
    ARCHITECTURE = 1
    CANARY = 2
    FULL = 3


def classify(path: str) -> tuple[Scope, str | None]:
    """Return the shared checks and any product whose dependency graph owns this path."""
    top, _, rest = path.partition("/")
    if top == ARCHITECTURE_PRODUCT and documentation(path):
        return Scope.ROOT, None
    if owned := owned_product(path):
        return Scope.ROOT, owned
    if top == "projects":
        product = rest.partition("/")[0]
        if product in PRODUCTS and "/" in rest:
            return Scope.ROOT, product
        raise Refused(f"{path} is in no product's directory: {', '.join(PRODUCTS)}")
    if top in ROOT_ONLY_DIRS or path in ROOT_ONLY or path in ROOT_ONLY_WORKFLOW_FILES:
        return Scope.ROOT, None
    if top == "ci" and (
        path.startswith(ROOT_ONLY_CI_PREFIXES) or path.endswith("_test.py") or path in ROOT_ONLY_CI_FILES
    ):
        return Scope.ROOT, None
    if top == ARCHITECTURE_PRODUCT:
        return Scope.ARCHITECTURE, None
    if top in HARNESS:
        return Scope.CANARY, None
    if top in FULL_CHECKS:
        return Scope.FULL, None
    raise Refused(
        f"{path} has no verification scope: classify it in ci/src/ci/core/changed_scope/domain/changes/service.py"
    )


def harness_capability(path: str) -> str | None:
    """Select the suite implemented by a changed core or CLI feature."""
    for prefix, capability in CAPABILITY_PREFIXES:
        if path.startswith(prefix):
            return capability
    return None


def plan_checks(
    scopes: set[Scope],
    products: tuple[str, ...],
    affected: tuple[CrateTarget, ...],
    canaries: tuple[CrateTarget, ...],
    lint: set[str],
    lock_products: frozenset[str],
    harness_checks: frozenset[str],
) -> Plan:
    """Combine repository checks with product obligations without promoting canaries to release proofs."""
    scope = max(scopes)
    replay_crates = ()
    if Scope.ARCHITECTURE in scopes and scope != Scope.FULL:
        replay_crates = tuple(CrateTarget(ARCHITECTURE_PRODUCT, name) for name in ("core", "cli"))
    if scope == Scope.FULL:
        harness_checks = frozenset()
    architecture_only = tuple(p for p in PRODUCTS if scope >= Scope.ARCHITECTURE and p not in products)
    lint_only = tuple(p for p in PRODUCTS if p in lint and p not in products and p not in architecture_only)
    perf_products = tuple(p for p in PERF_PRODUCTS if p in products or "performance" in harness_checks)
    enabled = set(harness_checks)
    if products or architecture_only or lint_only:
        enabled.add("lint")
    if products or architecture_only:
        enabled.add("architecture")
    if products:
        enabled.update(("gates", "tests", "msrv"))
    if affected:
        enabled.add("coverage")
    if affected or canaries:
        enabled.add("cross-os")
    if affected or canaries or replay_crates:
        enabled.add("crate")
    if perf_products:
        enabled.add("performance")
    skips = tuple(name for name in DECIDED if name not in enabled)
    return Plan(
        products=products,
        affected_crates=affected,
        perf_products=perf_products,
        skips=skips,
        lint_only=lint_only,
        lock_products=lock_products,
        architecture_only=architecture_only,
        canaries=canaries,
        replay_crates=replay_crates,
        harness_checks=harness_checks,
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
