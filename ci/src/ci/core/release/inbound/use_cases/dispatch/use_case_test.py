from ci.core.release.domain.dispatch.types import Request
from ci.core.release.inbound.use_cases.dispatch.use_case import UseCase


def test_forwards_request_and_returns_the_service_result():
    request = Request("ryo", "sha")
    expected = 4
    calls = []

    class Stub:
        def execute(self, value):
            calls.append(value)
            return expected

    assert UseCase(Stub()).run(request) == expected
    assert calls == [request]
