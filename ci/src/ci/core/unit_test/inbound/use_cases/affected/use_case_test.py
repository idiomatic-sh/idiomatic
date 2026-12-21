from ci.core.unit_test.domain.requests.types import Affected

from .use_case import UseCase


def test_forwards_request_and_normalizes_signal():
    request = Affected("main", False, True, True, None, ())
    calls = []

    class Service:
        def execute(self, value):
            calls.append(value)
            return -15

    assert UseCase(Service()).run(request) == 143
    assert calls == [request]
