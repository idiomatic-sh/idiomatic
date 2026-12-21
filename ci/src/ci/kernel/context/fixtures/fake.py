from dataclasses import dataclass

from ..interface import ContextOutboundPort
from ..types import ContextResult


@dataclass(frozen=True)
class FakeContext(ContextOutboundPort):
    context: ContextResult

    def read(self) -> ContextResult:
        return self.context
