from ci.core.secrets.application.scan.service import Service
from ci.core.secrets.domain.requests.types import Scan
from ci.core.secrets.outbound.scan.fixtures.fake import FakeScan


def test_injected_provider_receives_request_and_preserves_child_status():
    request = Scan(True)
    runner = FakeScan(-15)
    service = Service(runner)
    assert service.execute(request) == -15
    assert runner.calls == [request]
