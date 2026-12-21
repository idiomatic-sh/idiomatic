from dataclasses import dataclass, field

from ..interface import RunnerOutboundPort
from ..types import Outcome


@dataclass
class FakeRunner(RunnerOutboundPort):
    result: Outcome
    calls: list = field(default_factory=list)
    plans: list = field(default_factory=list)

    def command(self, selection, extra):
        self.plans.append(selection)
        return ("run", *(selection.packages if selection else ()), *extra)

    def run(self, command, report):
        self.calls.append((command, report))
        return self.result
