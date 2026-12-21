from dataclasses import dataclass, field

from ci.core.model_check.domain.requests.types import Proofs

from ..interface import ProofsOutboundPort
from ..types import Discovery, Evidence


@dataclass
class FakeProofs(ProofsOutboundPort):
    discovery: Discovery
    outcomes: dict[str, Evidence]
    verified: list[str] = field(default_factory=list)

    def subjects(self, request: Proofs) -> Discovery:
        return self.discovery

    def verify(self, subject: str) -> Evidence:
        self.verified.append(subject)
        return self.outcomes[subject]
