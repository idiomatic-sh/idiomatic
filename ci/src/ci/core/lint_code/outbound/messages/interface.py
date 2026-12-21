from typing import Protocol

from ci.core.lint_code.domain.requests.types import Messages

from .types import ExitStatus


class MessagesOutboundPort(Protocol):
    def run(self, request: Messages) -> ExitStatus:
        """Run messages and preserve the child exit status."""
        ...
