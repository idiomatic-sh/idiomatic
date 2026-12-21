from __future__ import annotations

from collections.abc import Mapping

from ci.core.release.outbound.workflows.interface import WorkflowsOutboundPort


class FakeWorkflows(WorkflowsOutboundPort):
    """Record which release was requested and watched."""

    def __init__(self, run_id: str | None = None) -> None:
        self.run_id = run_id
        self.calls: list[tuple] = []

    def dispatch(self, ref: str, inputs: Mapping[str, str]) -> str:
        self.calls.append(("dispatch", ref, dict(inputs)))
        if not self.run_id:
            raise RuntimeError(f"missing workflow run ID for {ref}")
        return self.run_id

    def watch(self, run_id: str) -> None:
        self.calls.append(("watch", run_id))
