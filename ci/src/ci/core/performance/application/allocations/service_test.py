from ci.core.performance.application.allocations.service import Service
from ci.core.performance.domain.requests.types import Allocations
from ci.core.performance.outbound.allocations.fixtures.fake import FakeAllocations


def test_injected_provider_receives_request_and_preserves_child_status():
    request = Allocations("MARKER", 5)
    runner = FakeAllocations(-15)
    service = Service(runner)
    assert service.execute(request) == -15
    assert runner.calls == [request]
