"""The `manifest` step's port: what every adapter of the step does."""

from __future__ import annotations

import typing


class Manifest(typing.Protocol):
    """The `manifest` step, done one way per adapter: cross-product targets and per-crate declarations in `asymptote.toml`."""

    def named(self, product: str) -> frozenset[str]:
        """The other products whose directory, or a path inside it, an input of a tool of `projects/<product>/asymptote.toml`
        names. An input of the whole tree names no product: the run-time reads of the whole tree are `RUN_TIME_READS`'."""
        ...

    def crates(self, product: str) -> tuple[tuple[str, str], ...]:
        """The ordered `(crate_short_name, cargo_package_name)` pairs declared as `crate/<short>` test tools in `projects/<product>/asymptote.toml`."""
        ...

    def lock_crates(self, product: str, group: str = "crate") -> frozenset[str]:
        """The short names of lock-backed tools in the requested group, such as crate/engine or coverage/cli."""
        ...
