from typing import Protocol

from ci.core.mutation_test.domain.requests.types import Campaign

from .types import ExitStatus


class CampaignOutboundPort(Protocol):
    def run(self, request: Campaign) -> ExitStatus:
        """Run campaign and preserve the child exit status."""
        ...
