from __future__ import annotations

import typing
from dataclasses import dataclass

from ci.kernel.products.domain.types import ARCHITECTURE_PRODUCT, PRODUCTS

if typing.TYPE_CHECKING:
    from ci.core.changed_scope.outbound.builds.interface import (
        BuildsOutboundPort as Builds,
    )
    from ci.core.changed_scope.outbound.diff.interface import DiffOutboundPort as Diff
    from ci.core.changed_scope.outbound.manifest.interface import (
        ManifestOutboundPort as Manifest,
    )
    from ci.core.changed_scope.outbound.suites.interface import (
        SuitesOutboundPort as Groups,
    )
from ci.core.changed_scope.domain.changes.errors import Refused
from ci.core.changed_scope.domain.changes.service import (
    BUILD_JOBS,
    PERF_PRODUCTS,
    _match_prefix,
    _reverse_closure,
    documentation,
    place,
    shared,
)
from ci.core.changed_scope.domain.changes.types import CrateTarget, Plan, Request


@dataclass(frozen=True, slots=True)
class Service:
    """The job, over the ports its composition supplies."""

    diff: Diff
    builds: Builds
    manifest: Manifest
    groups: Groups

    def execute(self, request: Request) -> Plan:
        """What the run `request` describes checks."""
        paths: tuple[str, ...] = ()
        lint: set[str] = set()
        full_checks: set[str] = set()
        directly_touched: set[str] = set()
        lock_products: set[str] = set()
        reads = {product: self.builds.built_on(product) | self.manifest.named(product) for product in PRODUCTS}
        if request.event == "pull_request":
            code = []
            for path in self.diff.paths(request.base):
                owner = place(path)
                if documentation(path):
                    if owner and path.startswith("projects/"):
                        lint.add(owner)
                    continue
                code.append(path)
                if owner:
                    directly_touched.add(owner)
                    if path.endswith(".lock"):
                        lock_products.add(owner)
                elif path.startswith(f"{ARCHITECTURE_PRODUCT}/"):
                    # All products lint shared definitions. Their owner also runs the full suite.
                    lint.update(PRODUCTS)
                    full_checks.add(ARCHITECTURE_PRODUCT)
                elif path not in request.repository_inputs and shared(path):
                    full_checks.update(PRODUCTS)
            paths = tuple(code)
            touched = full_checks | self.readers(directly_touched, reads)
            products = tuple(product for product in PRODUCTS if product in touched)
        elif request.event == "workflow_dispatch":
            if request.product not in PRODUCTS:
                raise Refused(f"{request.product!r} is not a product: {', '.join(PRODUCTS)}")
            products = (request.product,)
        else:
            raise Refused(f"{request.event} starts no verification")

        crates: list[CrateTarget] = []
        selected_products = set(products)
        for product in products:
            pulled_by_reader = bool(reads[product] & selected_products)
            if product in full_checks or product not in directly_touched or pulled_by_reader:
                crates.extend(CrateTarget(product, short) for short, _ in self.manifest.crates(product))
            else:
                crates.extend(self.affected_crates(product, paths))

        perf_products = tuple(product for product in products if product in PERF_PRODUCTS)
        lint_only = tuple(product for product in PRODUCTS if product in lint and product not in selected_products)
        skips = [] if products or lint_only else ["lint"]
        if not products:
            skips.extend(BUILD_JOBS)
        elif not crates:
            skips.extend(("cross-os", "coverage"))
        if not crates:
            skips.append("crate")
        if not perf_products:
            skips.append("performance")
        return Plan(products, tuple(crates), perf_products, tuple(skips), lint_only, frozenset(lock_products))

    def crate_rows(self, plan: Plan) -> list[dict[str, str | bool]]:
        """All crate matrices use the same rows. Choose one cache writer per product and macOS tool profile."""
        packages = {product: dict(self.manifest.crates(product)) for product in plan.products}
        api = {product: self.groups.api_package(product) for product in plan.products}
        seen_products = set()
        seen_profiles = set()
        rows = []
        for item, shard in zip(plan.crates, plan.shards(), strict=True):
            package = packages[item.product][item.crate]
            macos = "cross-os,api" if package == api[item.product] else "cross-os"
            profile = (item.product, macos)
            rows.append(
                {
                    **shard,
                    "package": package,
                    "macos_groups": macos,
                    "first": item.product not in seen_products,
                    "macos_writer": profile not in seen_profiles,
                }
            )
            seen_products.add(item.product)
            seen_profiles.add(profile)
        return rows

    def workspace_rows(self, plan: Plan) -> list[dict[str, str]]:
        """Scope packages to a strict subset for release gates while keeping MSRV workspace-wide."""
        rows = []
        for product in plan.products:
            declared = dict(self.manifest.crates(product))
            affected = [item.crate for item in plan.crates if item.product == product]
            packages = []
            if product not in plan.lock_products and len(affected) < len(declared):
                packages = [declared[crate] for crate in affected]
            rows.append(
                {
                    "product": product,
                    "msrv": self.builds.msrv(product),
                    "packages": ",".join(packages),
                }
            )
        return rows

    def release_test_rows(self, plan: Plan) -> list[dict[str, str]]:
        """Run independent Linux suites in parallel, leaving crate-owned memory proofs on their shards."""
        rows = []
        for product in plan.products:
            suites = ["documentation"]
            if self.groups.tools(product, "smoke"):
                suites.append("smoke")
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

    def affected_crates(self, product: str, paths: tuple[str, ...]) -> tuple[CrateTarget, ...]:
        """The crates of `product` affected by `paths`, closed over the workspace reverse-dependency graph."""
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
            else:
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
