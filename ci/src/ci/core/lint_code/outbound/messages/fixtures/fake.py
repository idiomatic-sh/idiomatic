from dataclasses import dataclass, field

from ci.core.lint_code.domain.requests.types import Messages

from ..interface import MessagesOutboundPort
from ..types import ExitStatus


@dataclass
class FakeMessages(MessagesOutboundPort):
    status: ExitStatus
    calls: list[Messages] = field(default_factory=list)

    def run(self, request: Messages) -> ExitStatus:
        self.calls.append(request)
        return self.status
