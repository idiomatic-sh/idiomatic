from ci.core.unit_test.domain.requests.types import Tests

from .use_case import UseCase


def test_forwards_request_and_normalizes_signal():
    request = Tests(".", "smoke", False, False, False, None)
    calls = []

    class Service:
        def execute(self, value):
            calls.append(value)
            return -15

    assert UseCase(Service()).run(request) == 143
    assert calls == [request]
