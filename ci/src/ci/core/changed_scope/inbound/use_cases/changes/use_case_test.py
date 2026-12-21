from ci.core.changed_scope.domain.changes.types import Plan, Request
from ci.core.changed_scope.inbound.use_cases.changes.use_case import UseCase


def test_forwards_request_and_returns_the_service_result():
    request = Request("pull_request", "", "feature")
    expected = Plan(("ryo",), (), (), ())
    calls = []

    class Stub:
        def execute(self, value):
            calls.append(value)
            return expected

    assert UseCase(Stub()).run(request) == expected
    assert calls == [request]
