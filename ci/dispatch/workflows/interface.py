"""The `workflows` step's port: what every adapter of the step does."""

from __future__ import annotations

import typing

if typing.TYPE_CHECKING:
    from collections.abc import Mapping


class Workflows(typing.Protocol):
    """The `workflows` step, done one way per adapter."""

    def dispatch(self, workflow: str, ref: str, inputs: Mapping[str, str]) -> str:
        """Dispatches `workflow` at `ref` with `inputs`, returning the UTC ISO-8601 timestamp taken before dispatch."""
        ...

    def find_run(self, workflow: str, ref: str, since: str) -> str | None:
        """Returns the database ID of the newest workflow_dispatch run of `workflow` on `ref` created at or after `since`."""
        ...

    def watch(self, run_id: str, interval: int) -> None:
        """Waits for `run_id` to complete, polling every `interval` seconds and raising on failure."""
        ...
