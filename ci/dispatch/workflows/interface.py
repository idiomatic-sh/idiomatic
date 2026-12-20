"""The `workflows` step's port: what every adapter of the step does."""

from __future__ import annotations

import typing

if typing.TYPE_CHECKING:
    from collections.abc import Mapping


class Workflows(typing.Protocol):
    """The `workflows` step, done one way per adapter."""

    def dispatch(self, workflow: str, ref: str, inputs: Mapping[str, str]) -> str:
        """Dispatch on the tag and return the ID of the newly created workflow run."""
        ...

    def watch(self, run_id: str, interval: int) -> None:
        """Waits for `run_id` to complete, polling every `interval` seconds and raising on failure."""
        ...
