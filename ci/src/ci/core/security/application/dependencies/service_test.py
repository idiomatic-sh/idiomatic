from ci.core.security.application.dependencies.service import Service
from ci.core.security.domain.requests.types import Dependencies
from ci.core.security.outbound.dependencies.fixtures.fake import FakeDependencies


def test_injected_provider_receives_request_and_preserves_child_status():
    request = Dependencies()
    runner = FakeDependencies(-15)
    service = Service(runner)
    assert service.execute(request) == -15
    assert runner.calls == [request]
