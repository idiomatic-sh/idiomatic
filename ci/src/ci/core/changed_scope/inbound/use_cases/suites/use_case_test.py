from ci.core.changed_scope.domain.suites.types import Request
from ci.core.changed_scope.inbound.use_cases.suites.use_case import UseCase


def test_forwards_request_and_returns_the_service_result():
    request = Request("ryo", ("memory",))
    expected = ("memory",)
    calls = []

    class Stub:
        def execute(self, value):
            calls.append(value)
            return expected

    assert UseCase(Stub()).run(request) == expected
    assert calls == [request]
