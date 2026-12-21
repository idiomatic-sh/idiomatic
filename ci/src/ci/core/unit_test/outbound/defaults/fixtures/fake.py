from dataclasses import dataclass, field

from ..interface import DefaultsOutboundPort


@dataclass
class FakeDefaults(DefaultsOutboundPort):
    status: int
    calls: list = field(default_factory=list)

    def run(self, request, packages):
        self.calls.append((request, packages))
        return self.status
