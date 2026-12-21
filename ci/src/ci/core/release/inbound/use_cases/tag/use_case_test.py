from ci.core.release.domain.tag.types import Request
from ci.core.release.inbound.use_cases.tag.use_case import UseCase


def test_forwards_request_and_returns_the_service_result():
    request = Request("HEAD", "ryo", True)
    expected = "verified-tag"
    calls = []

    class Stub:
        def execute(self, value):
            calls.append(value)
            return expected

    assert UseCase(Stub()).run(request) == expected
    assert calls == [request]
