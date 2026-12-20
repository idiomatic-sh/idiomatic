"""The `groups` job's use case: the order of its steps over their ports, and nothing else.

A job that runs the same groups for every product asks each product for the ones its tools declare, since asymptote refuses a
`--groups` naming a group no tool of the product declares. A group no product declares is refused, not dropped, so a misspelt
group never leaves a check unseen; so are a product with no `asymptote.toml` and a product left with no group to run.
The nightly workflow's check is one job per row of `nightly_rows`: the root's full groups (`repository`, `repository-check`,
`repository-nightly`) plus every slow, cross-OS, coverage, memory, benchmark, and release check for each selected product.
"""

from __future__ import annotations

import dataclasses
import typing

from ci.tag.use_case import PRODUCTS

if typing.TYPE_CHECKING:
    from ci.groups.manifest.interface import Manifest


# Nightly per-product rows beyond Linux combined check: cross-OS, release checks, benchmarks, and API.
NIGHTLY_LINUX_GROUPS = ("lint", "clippy", "check", "release-tests", "release-coverage", "memory", "nightly-32bit")
NIGHTLY_EXTRA_ROWS: tuple[tuple[str, str, str], ...] = (
    ("ubuntu-26.04-arm", "check,release-tests", "check-tests-arm"),
    ("ubuntu-26.04-arm", "cpu-instructions", "cpu-instructions"),
    ("macos-26", "check,release-tests", "check-tests-macos"),
    ("windows-2025", "check,release-tests", "check-tests-windows"),
    ("ubuntu-26.04", "release-clippy", "release-clippy"),
    ("ubuntu-26.04", "release-msrv", "release-msrv"),
    ("ubuntu-26.04", "release-dylint", "release-dylint"),
    ("ubuntu-26.04", "release-hack", "release-hack"),
    ("ubuntu-26.04", "release-resolution", "release-resolution"),
    ("ubuntu-26.04", "python-release", "python-release"),
    ("ubuntu-26.04", "bench", "bench"),
    ("ubuntu-26.04", "nightly-mutants", "nightly-mutants"),
    ("macos-26", "api", "api"),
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
        """The full nightly matrix for `nightly.yml`: the root's full groups plus every slow/cross-OS/release check for all
        products (or the single named `product` when supplied)."""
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
                "group": "repository,repository-check,repository-nightly",
                "root": ".",
            }
        ]
        extra_asked = tuple(dict.fromkeys(group for _, groups_csv, _ in NIGHTLY_EXTRA_ROWS for group in groups_csv.split(",")))
        all_asked = tuple(dict.fromkeys((*NIGHTLY_LINUX_GROUPS, *extra_asked)))
        for each in targets:
            # Validate every group referenced by NIGHTLY_LINUX_GROUPS and NIGHTLY_EXTRA_ROWS through `self.run()`,
            # so a typo in either table raises `Refused` instead of silently dropping checks.
            kept = set(self.run(Request(each, all_asked)))
            linux = tuple(group for group in NIGHTLY_LINUX_GROUPS if group in kept)
            if not linux:
                raise Refused(f"{each} declares none of {', '.join(NIGHTLY_LINUX_GROUPS)}")
            result.append(
                {
                    "label": f"{each}-linux",
                    "product": each,
                    "runner": "ubuntu-26.04",
                    "group": ",".join(linux),
                    "root": f"projects/{each}",
                }
            )
            has_api = self.manifest.has_api_package(each)
            for runner, groups_csv, label in NIGHTLY_EXTRA_ROWS:
                requested = tuple(groups_csv.split(","))
                if requested == ("api",) and not has_api:
                    continue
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
