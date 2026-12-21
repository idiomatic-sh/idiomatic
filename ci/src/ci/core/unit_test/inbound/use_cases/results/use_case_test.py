from ci.core.unit_test.domain.requests.types import Results

from .use_case import UseCase


def test_forwards_request_and_normalizes_signal():
    request = Results("workspace", ("--locked",))
    calls = []

    class Service:
        def execute(self, value):
            calls.append(value)
            return -15

    assert UseCase(Service()).run(request) == 143
    assert calls == [request]
