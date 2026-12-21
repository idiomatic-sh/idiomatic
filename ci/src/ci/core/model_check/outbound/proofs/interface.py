from typing import Protocol

from ci.core.model_check.domain.requests.types import Proofs

from .types import Discovery, Evidence


class ProofsOutboundPort(Protocol):
    def subjects(self, request: Proofs) -> Discovery:
        """Return the discovery status and eligible workspace members."""
        ...

    def verify(self, subject: str) -> Evidence:
        """Verify one member and report whether any proof succeeded."""
        ...
