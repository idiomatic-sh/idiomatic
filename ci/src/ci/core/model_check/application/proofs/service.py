from dataclasses import dataclass

from ci.core.model_check.domain.requests.types import Proofs
from ci.core.model_check.outbound.proofs.interface import ProofsOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: ProofsOutboundPort

    def execute(self, request: Proofs) -> int:
        status, subjects = self.provider.subjects(request)
        if status or not subjects:
            return status or 1
        for subject in subjects:
            verdict = self.provider.verify(subject).verdict()
            status = status or verdict
        return status
