"""The `groups` job's use case: the order of its steps over their ports, and nothing else.

A job that runs the same groups for every product asks each product for the ones its tools declare, since asymptote refuses a
`--groups` naming a group no tool of the product declares. A group no product declares is refused, not dropped, so a misspelt
group never leaves a check unseen; so are a product with no `asymptote.toml` and a product left with no group to run.
Nightly verification suites opt in product by product. Their groups may be absent from every manifest.
"""

from __future__ import annotations

import dataclasses
import typing

from ci.tag.use_case import PRODUCTS

if typing.TYPE_CHECKING:
    from ci.groups.manifest.interface import Manifest


# Runner, Asymptote group and installer profile. Each suite gets an independent row.
NIGHTLY_ROWS = (
    ("ubuntu-26.04", "32bit", "full"),
    ("ubuntu-26.04-arm", "cpu-instructions", "cpu-instructions"),
    ("ubuntu-26.04", "benchmarks", "full"),
    ("ubuntu-26.04", "mutants", "full"),
    ("ubuntu-26.04", "model-check", "model-check"),
    ("ubuntu-26.04", "fuzz", "fuzz"),
)
OPT_IN = {"model-check", "fuzz"}


class Refused(Exception):
    """A request the job cannot run, said before any group is named."""


@dataclasses.dataclass(frozen=True)
class Request:
    """What one run of the job is asked to do: the product, and the groups the job asks of every product, in order."""

    product: str
    asked: tuple[str, ...]


class UseCase:
    """The job, over the ports its composition supplies."""

    def __init__(self, manifest: Manifest) -> None:
        self.manifest = manifest

    def run(self, request: Request) -> tuple[str, ...]:
        """The groups of `request.asked`, in their order, that `request.product`'s tools declare."""
        declared = {product: self.manifest.groups(product) for product in PRODUCTS}
        if request.product not in declared:
            raise Refused(f"{request.product} is not a product: {', '.join(PRODUCTS)}")
        own = declared[request.product]
        if own is None:
            raise Refused(f"{request.product} has no projects/{request.product}/asymptote.toml")
        anyone = set().union(*(each for each in declared.values() if each is not None))
        unknown = [group for group in request.asked if group not in anyone]
        if unknown:
            raise Refused(f"no product declares {', '.join(unknown)}")
        kept = tuple(group for group in request.asked if group in own)
        if not kept:
            raise Refused(f"{request.product} declares none of {', '.join(request.asked)}")
        return kept

    def nightly_rows(self, product: str = "") -> tuple[dict[str, str], ...]:
        """Run root tool audits once alongside the selected product suites."""
        if product == "all":
            product = ""
        if product and product not in PRODUCTS:
            raise Refused(f"{product} is not a product: {', '.join(PRODUCTS)}")
        targets = (product,) if product else PRODUCTS
        result = [
            {
                "label": "root",
                "product": "root",
                "runner": "ubuntu-26.04",
                "group": "tool-audit",
                "root": ".",
                "profile": "full",
                "selector": "--groups=tool-audit",
            }
        ]
        for each in targets:
            declared = self.manifest.groups(each) or ()
            asked = tuple(group for _, group, _ in NIGHTLY_ROWS if group not in OPT_IN or group in declared)
            kept = self.run(Request(each, asked))
            for runner, group, profile in NIGHTLY_ROWS:
                if group not in kept:
                    continue
                row = {"product": each, "runner": runner, "group": group, "root": f"projects/{each}", "profile": profile}
                if group != "mutants":
                    result.append(dict(row, label=f"{each}-{group}", selector=f"--groups={group}"))
                    continue
                tools = self.manifest.tools(each, group)
                if not tools or not all(tools) or len(tools) != len(set(tools)):
                    raise Refused(f"{each} needs distinct tool ids in mutants")
                for tool in tools:
                    result.append(dict(row, label=f"{each}-{tool.replace('/', '-')}", tool=tool, selector=f"--tool={tool}"))
        return tuple(result)
