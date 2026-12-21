"""The `workflows` step's port: what every adapter of the step does."""

from __future__ import annotations

import typing

from .types import RunId

if typing.TYPE_CHECKING:
    from collections.abc import Mapping


class WorkflowsOutboundPort(typing.Protocol):
    """The `workflows` step, done one way per adapter."""

    def dispatch(self, ref: str, inputs: Mapping[str, str]) -> RunId:
        """Dispatch on the tag and return the ID of the newly created workflow run."""
        ...

    def watch(self, run_id: str) -> None:
        """Waits for `run_id` to complete, raising on failure."""
        ...
