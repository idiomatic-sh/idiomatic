from ci.core.lint_code.application.messages.service import Service
from ci.core.lint_code.domain.requests.types import Messages
from ci.core.lint_code.outbound.messages.fixtures.fake import FakeMessages


def test_injected_provider_receives_request_and_preserves_child_status():
    request = Messages("event.json")
    runner = FakeMessages(-15)
    service = Service(runner)
    assert service.execute(request) == -15
    assert runner.calls == [request]
