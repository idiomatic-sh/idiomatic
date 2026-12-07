"""The `changes` job's use case: the order of its steps over their ports, and nothing else.

Pull requests and pushes run the products under crates/<product>/ that changed in the event.
Repository-level checks run separately. Manual dispatch selects the named product directly.

Each checked product gets its Linux and platform jobs. When a dependency's version has no tag,
the dependent package cannot resolve it from crates.io. Its release-resolution row waits, and
Tastemaker's release waits for Ryo to publish that version. Other products finish independently.

The required gate accepts skips only for product callers the event did not select.
"""

from __future__ import annotations

import dataclasses
import typing

from ci.tag.use_case import PRODUCTS

if typing.TYPE_CHECKING:
    from ci.changes.builds.interface import Builds
    from ci.changes.diff.interface import Diff
    from ci.changes.pending.interface import Pending
    from ci.groups.manifest.interface import Manifest

# The release's check, one row per independent build, each run for every checked product: everything the Linux job does not
# run. A row's groups share one asymptote call, so its tools share one build. `store` is whether the row keeps an asymptote store
# (not for a group whose answer stands on state outside the repository: crates.io's live index, the newest release tag); `save`
# is whether its run seeds the Rust cache (one row per machine, since all of a machine's rows share the one key).
CHECK_ROWS: tuple[dict[str, str | bool], ...] = (
    {"runner": "ubuntu-26.04", "groups": "lint,clippy", "label": "quality", "store": True, "save": True},
    {"runner": "ubuntu-26.04", "groups": "python-release", "label": "python-release", "store": True, "save": True},
    {"runner": "ubuntu-26.04", "groups": "bench", "label": "bench", "store": False, "save": True},
    {"runner": "ubuntu-26.04", "groups": "check,release-tests,release-coverage", "label": "tests", "store": True, "save": False},
    {"runner": "ubuntu-26.04", "groups": "memory", "label": "memory", "store": False, "save": False},
    {"runner": "ubuntu-26.04", "groups": "release-clippy", "label": "release-clippy", "store": True, "save": False},
    {"runner": "macos-26", "groups": "api", "label": "api", "store": False, "save": False},
    {"runner": "ubuntu-26.04-arm", "groups": "check,release-tests", "label": "check-tests", "store": True, "save": True},
    {"runner": "macos-26", "groups": "check,release-tests", "label": "check-tests", "store": True, "save": True},
    {"runner": "windows-2025", "groups": "check,release-tests", "label": "check-tests", "store": True, "save": True},
    {"runner": "ubuntu-26.04", "groups": "release-msrv", "label": "release-msrv", "store": True, "save": False},
    {"runner": "ubuntu-26.04", "groups": "release-dylint", "label": "release-dylint", "store": True, "save": False},
    {"runner": "ubuntu-26.04", "groups": "release-hack", "label": "release-hack", "store": True, "save": False},
    {"runner": "ubuntu-26.04", "groups": "release-resolution", "label": "release-resolution", "store": False, "save": False},
)
# The row that resolves a product's packages afresh from crates.io, which waits while a product it builds against is unreleased.
RESOLUTION = "release-resolution"
# These are already-required suites for the listed products. A renamed or missing
# group must refuse their plan, otherwise a product could pass by deleting its tool.
REQUIRED_BY = {"bench": {"ryo"}, "python-release": {"ryo"}, "memory": {"ryo", "tastemaker"}}


def product_input(path: str, product: str) -> bool:
    """Cargo source and test trees, package inputs and checked-in quality configurations that feed the product."""
    prefix = f"crates/{product}/"
    if not path.startswith(prefix):
        return False
    *parents, filename = path.removeprefix(prefix).split("/")
    directories = set(parents)
    if filename.casefold() in {"readme", "readme.md", "readme.rst"}:
        return False
    if directories & {"src", "tests", "benches", "examples", "fixtures", "benchmarks"}:
        return True
    if filename.lower().endswith((".md", ".rst")):
        return False
    return filename in {
        "Cargo.toml", "Cargo.lock", "build.rs", "LICENSE", "api.txt", "asymptote.toml", "tastemaker.toml",
        "tastemaker.lock", "rust-toolchain.toml", "release-plz.toml", "clippy.toml", "deny.toml", "rustfmt.toml",
    } or bool(directories & {".asymptote", ".cargo", ".config", "distribution", "tastemaker"})


class Refused(Exception):
    """A request the job cannot run, said before any product is named."""


@dataclasses.dataclass(frozen=True)
class Request:
    """What one run of the job is asked to decide: the event that started the run, and a hand run's product."""

    event: str
    product: str
    base: str = ""
    head: str = ""


@dataclasses.dataclass(frozen=True)
class Plan:
    """Concrete check rows and the independent main-push calls that own their verified releases."""

    products: tuple[str, ...]
    rows: tuple[dict[str, object], ...]
    pipelines: tuple[dict, ...]
    skips: tuple[str, ...]


class UseCase:
    """The job, over the ports its composition supplies."""

    def __init__(self, diff: Diff, builds: Builds, pending: Pending, manifest: Manifest) -> None:
        self.diff = diff
        self.builds = builds
        self.pending = pending
        self.manifest = manifest

    def run(self, request: Request) -> Plan:
        """What the run `request` describes checks."""
        if request.event in {"pull_request", "push"}:
            if not request.base or not request.head:
                raise Refused(f"{request.event} requires both base and head revisions")
            paths = self.diff.paths(request.base, request.head, merge_base=request.event == "pull_request")
            products = tuple(product for product in PRODUCTS if any(product_input(path, product) for path in paths))
        elif request.event == "workflow_dispatch":
            if request.product not in PRODUCTS:
                raise Refused(f"{request.product!r} is not a product: {', '.join(PRODUCTS)}")
            products = (request.product,)
        else:
            raise Refused(f"{request.event} starts no check")
        dependencies = {product: self.builds.built_on(product) for product in products}
        required = frozenset().union(*dependencies.values())
        unreleased = self.pending.unreleased(required) if required else frozenset()
        checks = {}
        for product in products:
            groups = self.manifest.groups(product)
            if not groups:
                raise Refused(f"{product} has no declared check groups")
            waiting = dependencies[product] & unreleased
            rows = []
            for row in CHECK_ROWS:
                group = row["groups"]
                if group in REQUIRED_BY and product not in REQUIRED_BY[group]:
                    continue
                if group == RESOLUTION and waiting:
                    continue
                missing = set(group.split(",")) - groups
                if missing:
                    raise Refused(f"{product} check {row['label']} needs undeclared groups: {sorted(missing)}")
                bench = group == "bench"
                rows.append({
                    "product": product, "root": f"crates/{product}", **row,
                    "timeout": 390 if bench else 360, "receipts": "target/benchmark/" if bench else "",
                    "environment": {"CARGO_BUILD_JOBS": "6"} if bench else {},
                    "cache": f"{product}-{group}" if group in {"bench", "python-release"} else product,
                })
            checks[product] = {"product": product, "rows": rows, "publish": not waiting}
        # Each independent product gets its own native workflow call. Only an actually unpublished
        # dependency pairs two products. Their checks still start together inside that call.
        paired = {}
        for product in products:
            pending = dependencies[product] & unreleased
            together = pending & checks.keys()
            if together:
                if len(pending) != 1:
                    raise Refused(f"{product} needs multiple unpublished dependencies: {sorted(pending)}")
                prerequisite, = together
                if prerequisite in paired or not checks[prerequisite]["publish"]:
                    raise Refused(f"unsupported publication dependencies for {product}")
                paired[prerequisite] = product
        pipelines = tuple(
            {"project": checks[p], "dependent": checks.get(paired.get(p))}
            for p in products if p not in paired.values()
        )
        rows = tuple(row for project in checks.values() for row in project["rows"])
        enabled = "push-products" if request.event == "push" else "products"
        skips = tuple(name for name in ("products", "push-products") if not rows or name != enabled)
        return Plan(products, rows, pipelines, skips)
