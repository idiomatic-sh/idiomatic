from __future__ import annotations

import math
import typing
from dataclasses import dataclass

from ci.kernel.products.domain.types import PRODUCTS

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
    Scope,
    _match_prefix,
    _reverse_closure,
    classify,
    documentation,
    harness_capability,
    plan_checks,
)
from ci.core.changed_scope.domain.changes.types import CrateTarget, Plan, Request


MAX_CRATES_PER_SHARD = 8
MAX_CRATE_SHARDS = 4


@dataclass(frozen=True, slots=True)
class Service:
    """The job, over the ports its composition supplies."""

    diff: Diff
    builds: Builds
    manifest: Manifest
    groups: Groups

    def execute(self, request: Request) -> Plan:
        """What the run `request` describes checks."""
        paths: list[str] = []
        scopes = {Scope.ROOT}
        harness_checks: set[str] = set()
        lint: set[str] = set()
        directly_touched: set[str] = set()
        lock_products: set[str] = set()
        if request.event == "pull_request":
            for path in self.diff.paths(request.base):
                shared, owner = classify(path)
                scopes.add(shared)
                if shared == Scope.CANARY and (capability := harness_capability(path)):
                    harness_checks.add(capability)
                if not owner:
                    continue
                if documentation(path):
                    if path.startswith("projects/"):
                        lint.add(owner)
                    continue
                paths.append(path)
                directly_touched.add(owner)
                if path.endswith(".lock"):
                    lock_products.add(owner)
        elif request.event == "workflow_dispatch" and request.product:
            if request.product not in PRODUCTS:
                raise Refused(f"{request.product!r} is not a product: {', '.join(PRODUCTS)}")
        elif request.event in ("workflow_dispatch", "push"):
            scopes.add(Scope.FULL)
        else:
            raise Refused(f"{request.event} starts no verification")

        scope = max(scopes)
        narrow = set()
        if scope == Scope.FULL:
            products = PRODUCTS
        elif request.event == "workflow_dispatch":
            products = (request.product,)
        elif directly_touched:
            reads = {product: self.builds.built_on(product) | self.manifest.named(product) for product in PRODUCTS}
            touched = self.readers(directly_touched, reads)
            products = tuple(product for product in PRODUCTS if product in touched)
            # A reader checks its entire workspace even when it also has a direct edit.
            narrow = {product for product in directly_touched if not reads[product] & touched}
        else:
            products = ()

        affected = []
        canaries = []
        for product in PRODUCTS:
            if product in narrow:
                affected.extend(self.affected_crates(product, tuple(paths)))
            elif product in products:
                affected.extend(CrateTarget(product, short) for short, _ in self.manifest.crates(product))
            if scope == Scope.CANARY:
                declared = self.manifest.crates(product)
                if not declared:
                    raise Refused(f"{product} declares no canary crate")
                first, _ = declared[0]
                canaries.append(CrateTarget(product, first))

        return plan_checks(
            scopes,
            products,
            tuple(affected),
            tuple(canaries),
            lint,
            frozenset(lock_products),
            frozenset(harness_checks),
        )

    def crate_rows(self, crates: tuple[CrateTarget, ...]) -> list[dict[str, str | bool]]:
        """Batch affected crates per product, sharding >8 crates across up to 4 balanced group rows."""
        grouped: dict[str, list[str]] = {}
        for item in crates:
            grouped.setdefault(item.product, []).append(item.crate)
        rows: list[dict[str, str | bool]] = []
        for product, selected in grouped.items():
            packages = dict(self.manifest.crates(product))
            shard_count = min(MAX_CRATE_SHARDS, math.ceil(len(selected) / MAX_CRATES_PER_SHARD))
            for index in range(shard_count):
                chunk = selected[index::shard_count]
                label = product if shard_count == 1 else f"{product} {index + 1}/{shard_count}"
                rows.append(
                    {
                        "product": product,
                        "label": label,
                        "groups": ",".join(f"crate/{crate}" for crate in chunk),
                        "package": ",".join(packages[crate] for crate in chunk),
                        "first": index == 0,
                    }
                )
        return rows

    def msrv_rows(self, plan: Plan) -> list[dict[str, str]]:
        return [{"product": product, "msrv": self.builds.msrv(product)} for product in plan.msrv_products]

    def workspace_rows(self, plan: Plan) -> list[dict[str, str]]:
        """Scope packages to a strict subset for release gates."""
        rows = []
        for product in plan.products:
            declared = dict(self.manifest.crates(product))
            affected = [item.crate for item in plan.affected_crates if item.product == product]
            packages = []
            if product not in plan.lock_products and len(affected) < len(declared):
                packages = [declared[crate] for crate in affected]
            rows.append({"product": product, "packages": ",".join(packages)})
        return rows

    def release_test_rows(self, plan: Plan) -> list[dict[str, str]]:
        """Run independent Linux suites in parallel, leaving crate-owned memory proofs on their shards."""
        rows = []
        for product in plan.products:
            suites = ["documentation"]
            if self.groups.tools(product, "smoke"):
                suites.append("smoke")
            memory = set(self.groups.tools(product, "memory"))
            for item in plan.affected_crates:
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
