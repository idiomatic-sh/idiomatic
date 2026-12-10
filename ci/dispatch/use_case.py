"""The `dispatch` job's use case: dispatches and awaits `release.yml` for each tagged product in order.

One product's release finishes before the next starts (in `PRODUCTS` order, ryo before tastemaker, since tastemaker depends
on ryo's crates on crates.io). Each run is found by polling `workflow_dispatch` runs on the product's tag created since the
timestamp recorded right before dispatch, and watched at a 60-second interval to stay well within GitHub's hourly token limit.
"""

from __future__ import annotations

import dataclasses
import time
import typing

from ci.tag.use_case import PRODUCTS

if typing.TYPE_CHECKING:
    from collections.abc import Callable

    from ci.dispatch.tags.interface import Tags
    from ci.dispatch.workflows.interface import Workflows

WORKFLOW = "release.yml"
POLL_ATTEMPTS = 20
POLL_INTERVAL_SECONDS = 15
WATCH_INTERVAL_SECONDS = 60


class Refused(Exception):
    """A request the job cannot run, said before any workflow is dispatched."""


@dataclasses.dataclass(frozen=True)
class Request:
    """What one run of the job is asked to do: the tagged products and the commit they were tagged at."""

    products: tuple[str, ...]
    commit: str
    workflow: str = WORKFLOW
    publish: bool = True


class UseCase:
    """The job, over the ports its composition supplies."""

    def __init__(self, tags: Tags, workflows: Workflows, sleep: Callable[[float], None] = time.sleep) -> None:
        self.tags = tags
        self.workflows = workflows
        self.sleep = sleep

    def run(self, request: Request) -> int:
        """Dispatches and awaits each product's release run in order: 0 when every run succeeds."""
        if not request.commit.strip():
            raise Refused("commit SHA is required")
        unknown = [product for product in request.products if product not in PRODUCTS]
        if unknown:
            raise Refused(f"unknown product(s): {', '.join(unknown)}; expected {', '.join(PRODUCTS)}")
        if not request.products:
            return 0
        # Resolve every product's tag before dispatching anything, so a missing tag fails before partial releases start.
        resolved: list[tuple[str, str]] = []
        for product in request.products:
            found_tag = self.tags.tag_for_commit(product, request.commit)
            if found_tag is None:
                raise Refused(f"no release tag for {product} at {request.commit}")
            resolved.append((product, found_tag))
        for product, found_tag in resolved:
            since = self.workflows.dispatch(
                request.workflow,
                found_tag,
                {"product": product, "publish": "true" if request.publish else "false"},
            )
            run_id = self._wait_for_run(request.workflow, found_tag, since)
            self.workflows.watch(run_id, WATCH_INTERVAL_SECONDS)
        return 0

    def _wait_for_run(self, workflow: str, ref: str, since: str) -> str:
        for attempt in range(POLL_ATTEMPTS):
            run_id = self.workflows.find_run(workflow, ref, since)
            if run_id:
                return run_id
            if attempt + 1 < POLL_ATTEMPTS:
                self.sleep(POLL_INTERVAL_SECONDS)
        raise RuntimeError(f"no release run for {ref} started within 5 minutes")
