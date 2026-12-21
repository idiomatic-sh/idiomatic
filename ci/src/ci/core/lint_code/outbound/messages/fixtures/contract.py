from ci.core.lint_code.domain.requests.types import Messages

from ..interface import MessagesOutboundPort


def check(port: MessagesOutboundPort) -> None:
    assert port.run(Messages("event.json")) == 37
