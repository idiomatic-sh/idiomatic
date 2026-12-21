from __future__ import annotations

from ci.core.changed_scope.outbound.builds.interface import BuildsOutboundPort
from ci.core.changed_scope.outbound.builds.types import WorkspaceCrates

DEFAULT_GRAPHS: dict[str, WorkspaceCrates] = {
    "ryo": WorkspaceCrates(
        members={
            "idiomatic-sh-ryo-table": "projects/ryo/crates/kernel/table/interface",
            "idiomatic-sh-ryo-engine": "projects/ryo/crates/engine",
            "idiomatic-sh-ryo-sdk": "projects/ryo/crates/edges/sdk",
        },
        rdeps={
            "idiomatic-sh-ryo-table": frozenset({"idiomatic-sh-ryo-engine"}),
            "idiomatic-sh-ryo-engine": frozenset({"idiomatic-sh-ryo-sdk"}),
            "idiomatic-sh-ryo-sdk": frozenset(),
        },
    ),
    "tastemaker": WorkspaceCrates(
        members={
            "idiomatic-sh-tastemaker-core": "projects/tastemaker/crates/core",
            "idiomatic-sh-tastemaker": "projects/tastemaker/cli",
        },
        rdeps={
            "idiomatic-sh-tastemaker-core": frozenset({"idiomatic-sh-tastemaker"}),
            "idiomatic-sh-tastemaker": frozenset(),
        },
    ),
    "asymptote": WorkspaceCrates(
        members={
            "idiomatic-sh-asymptote-core": "projects/asymptote/crates/core",
            "idiomatic-sh-asymptote": "projects/asymptote/cli",
        },
        rdeps={
            "idiomatic-sh-asymptote-core": frozenset({"idiomatic-sh-asymptote"}),
            "idiomatic-sh-asymptote": frozenset(),
        },
    ),
}


class FakeBuilds(BuildsOutboundPort):
    """Products that locally build against another product's tree via `[patch.crates-io]`."""

    def __init__(
        self,
        built: dict[str, set[str]] | None = None,
        graphs: dict[str, WorkspaceCrates] | None = None,
    ) -> None:
        self.table = {} if built is None else built
        self.graphs = DEFAULT_GRAPHS if graphs is None else graphs

    def msrv(self, product: str) -> str:
        return "1.97"

    def built_on(self, product: str) -> frozenset[str]:
        return frozenset(self.table.get(product, set()))

    def crate_graph(self, product: str) -> WorkspaceCrates:
        return self.graphs.get(product, WorkspaceCrates())
