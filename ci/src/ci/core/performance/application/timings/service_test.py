from ci.core.performance.application.timings.service import Service
from ci.core.performance.domain.requests.types import Timings
from ci.core.performance.outbound.timings.fixtures.fake import FakeTimings


def test_injected_provider_receives_request_and_preserves_child_status():
    request = Timings("HEAD", None, "demo", None, None)
    runner = FakeTimings(-15)
    service = Service(runner)
    assert service.execute(request) == -15
    assert runner.calls == [request]
