from __future__ import annotations

import typing
from dataclasses import dataclass

from ci.kernel.products.domain.types import PRODUCTS

if typing.TYPE_CHECKING:
    from ci.core.changed_scope.outbound.manifest.interface import (
        ManifestOutboundPort as Manifest,
    )
    from ci.core.changed_scope.outbound.suites.interface import (
        SuitesOutboundPort as Groups,
    )
from ci.core.changed_scope.domain.suites.errors import Refused
from ci.core.changed_scope.domain.suites.service import (
    FEATURES,
    OPT_IN,
    SUITE_ROWS,
    select,
)
from ci.core.changed_scope.domain.suites.types import Request


@dataclass(frozen=True, slots=True)
class Service:
    """The job, over the ports its composition supplies."""

    manifest: Manifest
    groups: Groups

    def execute(self, request: Request) -> tuple[str, ...]:
        """The groups of `request.asked`, in their order, that `request.product`'s tools declare."""
        declared = {product: self.groups.groups(product) for product in PRODUCTS}
        return select(request, declared)

    @staticmethod
    def targets(product: str) -> tuple[str, ...]:
        if product in ("", "all"):
            return PRODUCTS
        if product not in PRODUCTS:
            raise Refused(f"{product} is not a product: {', '.join(PRODUCTS)}")
        return (product,)

    def cross_os_rows(self, product: str = "") -> list[dict[str, str | bool]]:
        """Select every crate with one build cache writer per product and one tool cache writer per profile."""
        rows = []
        for each in self.targets(product):
            api = self.groups.api_package(each)
            profiles = set()
            for index, (crate, package) in enumerate(self.manifest.crates(each)):
                groups = "cross-os,api" if package == api else "cross-os"
                rows.append(
                    {
                        "product": each,
                        "crate": crate,
                        "package": package,
                        "groups": groups,
                        "first": index == 0,
                        "writer": groups not in profiles,
                    }
                )
                profiles.add(groups)
        return rows

    def suite_rows(self, product: str = "") -> tuple[dict[str, str], ...]:
        """Run root tool audits once alongside the selected product suites."""
        targets = self.targets(product)
        result = [
            {
                "label": "root",
                "feature": "security",
                "product": "root",
                "architecture": "x86_64",
                "group": "tool-audit",
                "root": ".",
                "profile": "full",
            }
        ]
        for each in targets:
            declared = self.groups.groups(each) or ()
            asked = tuple(group for _, group, _ in SUITE_ROWS if group not in OPT_IN or group in declared)
            kept = self.execute(Request(each, asked))
            for architecture, group, profile in SUITE_ROWS:
                if group not in kept:
                    continue
                row = {
                    "feature": FEATURES[group],
                    "product": each,
                    "architecture": architecture,
                    "group": group,
                    "root": f"projects/{each}",
                    "profile": profile,
                }
                if group != "mutations":
                    result.append(dict(row, label=f"{each}-{group}"))
                    continue
                tools = self.groups.tools(each, group)
                if not tools or not all(tools) or len(tools) != len(set(tools)):
                    raise Refused(f"{each} needs distinct tool ids in mutations")
                for tool in tools:
                    result.append(dict(row, label=f"{each}-{tool.replace('/', '-')}", tool=tool))
        return tuple(result)
