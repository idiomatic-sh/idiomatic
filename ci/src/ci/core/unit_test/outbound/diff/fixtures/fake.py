from dataclasses import dataclass, field

from ..interface import DiffOutboundPort
from ..types import Changes


@dataclass
class FakeDiff(DiffOutboundPort):
    result: Changes
    calls: list = field(default_factory=list)

    def changes(self, base, files):
        self.calls.append((base, files))
        return Changes(self.result.root, files, self.result.workspace_inputs) if files is not None else self.result
