from ci.core.lint_code.application.diagnostics.service import Service
from ci.core.lint_code.domain.requests.types import Diagnostics
from ci.core.lint_code.outbound.diagnostics.fixtures.fake import FakeDiagnostics


def test_injected_provider_receives_request_and_preserves_child_status():
    request = Diagnostics(True)
    runner = FakeDiagnostics(-15)
    service = Service(runner)
    assert service.execute(request) == -15
    assert runner.calls == [request]
