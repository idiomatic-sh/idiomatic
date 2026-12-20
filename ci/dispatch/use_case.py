"""Dispatch and await the release of a single product on its verified tag."""

from __future__ import annotations

import dataclasses
import typing

from ci.tag.use_case import PRODUCTS

if typing.TYPE_CHECKING:
    from ci.dispatch.tags.interface import Tags
    from ci.dispatch.workflows.interface import Workflows

WORKFLOW = "release.yml"
WATCH_INTERVAL_SECONDS = 60


class Refused(Exception):
    """A request the job cannot run, said before any workflow is dispatched."""


@dataclasses.dataclass(frozen=True)
class Request:
    """The product and the commit at which it was tagged."""

    product: str
    commit: str


class UseCase:
    """The job, over the ports its composition supplies."""

    def __init__(self, tags: Tags, workflows: Workflows) -> None:
        self.tags = tags
        self.workflows = workflows

    def run(self, request: Request) -> int:
        """Resolve the exact version tag at the selected commit before dispatching."""
        if not request.commit.strip():
            raise Refused("commit SHA is required")
        if request.product not in PRODUCTS:
            raise Refused(f"unknown product {request.product!r}")
        ref = self.tags.tag_for_commit(request.product, request.commit)
        if ref is None:
            raise Refused(f"no release tag for {request.product} at {request.commit}")
        run_id = self.workflows.dispatch(WORKFLOW, ref, {"product": request.product})
        self.workflows.watch(run_id, WATCH_INTERVAL_SECONDS)
        return 0
