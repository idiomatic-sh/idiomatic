"""The `groups` job's use case: the order of its steps over their ports, and nothing else.

A job that runs the same groups for every product asks each product for the ones its tools declare, since asymptote refuses a
`--groups` naming a group no tool of the product declares. A group no product declares is refused, not dropped, so a misspelt
group never leaves a check unseen; so are a product with no `asymptote.toml` and a product left with no group to run.
On pull requests and pushes to main, `check.yml` runs the full Linux suites and cross-OS
`check-all-targets`, `test-default` and `test-bdd`, plus `api` on macOS when applicable.
`nightly.yml` runs only `repository-nightly`, `nightly-32bit`, `cpu-instructions`, `bench` and `nightly-mutants`.
"""

from __future__ import annotations

import dataclasses
import typing

from ci.tag.use_case import PRODUCTS

if typing.TYPE_CHECKING:
    from ci.groups.manifest.interface import Manifest


# Strictly nightly-only per-product rows; every PR/cross-OS/coverage/release check runs upfront in `check.yml`.
NIGHTLY_ROWS: tuple[tuple[str, str, str], ...] = (
    ("ubuntu-26.04", "nightly-32bit", "nightly-32bit"),
    ("ubuntu-26.04-arm", "cpu-instructions", "cpu-instructions"),
    ("ubuntu-26.04", "bench", "bench"),
    ("ubuntu-26.04", "nightly-mutants", "nightly-mutants"),
)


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
        """The strictly nightly-only matrix for `nightly.yml`: root `repository-nightly` plus only the slow nightly suites
        not already run in `check.yml`, for all products (or the single named `product` when supplied)."""
        if product == "all":
            product = ""
        if product and product not in PRODUCTS:
            raise Refused(f"{product} is not a product: {', '.join(PRODUCTS)}")
        targets = (product,) if product else PRODUCTS
        result: list[dict[str, str]] = [
            {
                "label": "root",
                "product": "root",
                "runner": "ubuntu-26.04",
                "group": "repository-nightly",
                "root": ".",
            }
        ]
        all_asked = tuple(dict.fromkeys(group for _, groups_csv, _ in NIGHTLY_ROWS for group in groups_csv.split(",")))
        for each in targets:
            # Validate every group referenced by NIGHTLY_ROWS through `self.run()`,
            # so a typo in the table raises `Refused` instead of silently dropping checks.
            kept = set(self.run(Request(each, all_asked)))
            for runner, groups_csv, label in NIGHTLY_ROWS:
                requested = tuple(groups_csv.split(","))
                matched = tuple(group for group in requested if group in kept)
                if matched == ("nightly-mutants",):
                    tools = self.manifest.tools(each, "nightly-mutants")
                    if not tools or not all(tools) or len(tools) != len(set(tools)):
                        raise Refused(f"{each} needs distinct tool ids in nightly-mutants")
                    for tool in tools:
                        result.append(
                            {
                                "label": f"{each}-{tool.replace('/', '-')}",
                                "product": each,
                                "runner": runner,
                                "group": "nightly-mutants",
                                "tool": tool,
                                "root": f"projects/{each}",
                            }
                        )
                elif matched:
                    result.append(
                        {
                            "label": f"{each}-{label}",
                            "product": each,
                            "runner": runner,
                            "group": ",".join(matched),
                            "root": f"projects/{each}",
                        }
                    )
        return tuple(result)
