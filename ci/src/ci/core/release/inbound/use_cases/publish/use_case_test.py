from pathlib import Path

from ci.core.release.domain.publish.types import Request
from ci.core.release.inbound.use_cases.publish.use_case import UseCase


def test_forwards_request_and_returns_the_service_result():
    request = Request(("alpha",), True, Path("dist"), "HEAD")
    expected = 3
    calls = []

    class Stub:
        def execute(self, value):
            calls.append(value)
            return expected

    assert UseCase(Stub()).run(request) == expected
    assert calls == [request]
