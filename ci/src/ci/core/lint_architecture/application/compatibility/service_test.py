from ci.core.lint_architecture.application.compatibility.service import (
    Service,
)
from ci.core.lint_architecture.domain.requests.types import Compatibility
from ci.core.lint_architecture.outbound.compatibility.fixtures.fake import (
    FakeCompatibility,
)


def test_injected_provider_receives_request_and_preserves_child_status():
    request = Compatibility()
    runner = FakeCompatibility(-15)
    service = Service(runner)
    assert service.execute(request) == -15
    assert runner.calls == [request]
