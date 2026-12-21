from collections import deque

from ci.core.changed_scope.domain.changes.errors import Refused
from ci.kernel.products.domain.types import ARCHITECTURE_PRODUCT, PRODUCTS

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
    ARCHITECTURE_PRODUCT,
    "tastemaker.toml",
    "tastemaker.lock",
    "asymptote.toml",
    ".gitattributes",
    ".gitignore",
)

ROOT_ONLY = (
    "pytest.toml",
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

ROOT_ONLY_DIRS = (".agents", "docs")

ROOT_ONLY_CI_PREFIXES = (
    "ci/src/ci/core/release/",
    "ci/src/ci/cli/release/",
)

ROOT_ONLY_CI_FILES = frozenset(
    {
        "ci/src/ci/core/changed_scope/workflows_test.py",
    }
)

PRODUCT_SCOPED_PREFIXES = (("tools/perf/e2e-gate/", "ryo"),)

BUILD_JOBS = ("architecture", "cross-os", "coverage", "gates", "tests", "msrv")

DECIDED = ("lint", *BUILD_JOBS, "crate", "performance")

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
    raise Refused(
        f"{path} is neither shared nor the root's alone: name it in SHARED or ROOT_ONLY of ci/src/ci/core/changed_scope/domain/changes/service.py"
    )


def shared(path: str) -> bool:
    """Whether every product's verification reads `path`."""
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
