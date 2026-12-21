from __future__ import annotations

import typing
from dataclasses import dataclass

from ci.core.release.domain.dispatch.service import validate

if typing.TYPE_CHECKING:
    from ci.core.release.outbound.references.interface import (
        ReferencesOutboundPort as Tags,
    )
    from ci.core.release.outbound.workflows.interface import (
        WorkflowsOutboundPort as Workflows,
    )
from ci.core.release.domain.dispatch.errors import Refused
from ci.core.release.domain.dispatch.types import (
    Request,
)


@dataclass(frozen=True, slots=True)
class Service:
    """The job, over the ports its composition supplies."""

    tags: Tags
    workflows: Workflows

    def execute(self, request: Request) -> int:
        """Resolve the exact version tag at the selected commit before dispatching."""
        validate(request)
        ref = self.tags.tag_for_commit(request.product, request.commit)
        if ref is None:
            raise Refused(f"no release tag for {request.product} at {request.commit}")
        run_id = self.workflows.dispatch(ref, {"product": request.product})
        self.workflows.watch(run_id)
        return 0
