from dataclasses import dataclass, field

from ..interface import ResultsOutboundPort
from ..types import Outcome


@dataclass
class FakeResults(ResultsOutboundPort):
    result: Outcome
    calls: list = field(default_factory=list)

    def run(self, arguments):
        self.calls.append(arguments)
        return self.result
