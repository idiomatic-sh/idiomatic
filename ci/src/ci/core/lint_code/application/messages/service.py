from dataclasses import dataclass

from ci.core.lint_code.domain.requests.types import Messages
from ci.core.lint_code.outbound.messages.interface import MessagesOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: MessagesOutboundPort

    def execute(self, request: Messages) -> int:
        return self.provider.run(request)
