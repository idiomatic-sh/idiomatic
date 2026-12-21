from __future__ import annotations

import typing
from dataclasses import dataclass

from ci.kernel.products.domain.types import PRODUCTS

if typing.TYPE_CHECKING:
    from ci.core.changed_scope.outbound.suites.interface import (
        SuitesOutboundPort as Manifest,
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

    def execute(self, request: Request) -> tuple[str, ...]:
        """The groups of `request.asked`, in their order, that `request.product`'s tools declare."""
        declared = {product: self.manifest.groups(product) for product in PRODUCTS}
        return select(request, declared)

    def suite_rows(self, product: str = "") -> tuple[dict[str, str], ...]:
        """Run root tool audits once alongside the selected product suites."""
        if product == "all":
            product = ""
        if product and product not in PRODUCTS:
            raise Refused(f"{product} is not a product: {', '.join(PRODUCTS)}")
        targets = (product,) if product else PRODUCTS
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
            declared = self.manifest.groups(each) or ()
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
                tools = self.manifest.tools(each, group)
                if not tools or not all(tools) or len(tools) != len(set(tools)):
                    raise Refused(f"{each} needs distinct tool ids in mutations")
                for tool in tools:
                    result.append(dict(row, label=f"{each}-{tool.replace('/', '-')}", tool=tool))
        return tuple(result)
