from dataclasses import dataclass

from ..interface import SuitesOutboundPort
from ..types import Suite, SuitesResult


@dataclass
class FakeSuites(SuitesOutboundPort):
    outcomes: dict[Suite, int]

    def run(self, request: Suite) -> SuitesResult:
        return SuitesResult(self.outcomes[request])
