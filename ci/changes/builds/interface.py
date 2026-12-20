"""The `builds` step's port: what every adapter of the step does."""

from __future__ import annotations

import dataclasses
import typing


@dataclasses.dataclass(frozen=True)
class WorkspaceCrates:
    """One product's Cargo workspace crates and local reverse-dependency graph, with repo-relative POSIX paths."""

    members: dict[str, str] = dataclasses.field(default_factory=dict)
    rdeps: dict[str, frozenset[str]] = dataclasses.field(default_factory=dict)
    external_rdeps: dict[str, frozenset[str]] = dataclasses.field(default_factory=dict)


class Builds(typing.Protocol):
    """The `builds` step, done one way per adapter: the other products whose tree a product builds against, and its workspace crate graph."""

    def built_on(self, product: str) -> frozenset[str]:
        """The products whose directories `projects/<product>/Cargo.toml` patches its crates.io dependencies to."""
        ...

    def crate_graph(self, product: str) -> WorkspaceCrates:
        """The workspace members, reverse-dependency edges, and local path-dependency dependents of `projects/<product>/Cargo.toml`."""
        ...

    def msrv(self, product: str) -> str:
        """The workspace Rust version inherited by the command line crate."""
        ...
