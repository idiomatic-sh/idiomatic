import pytest
from ci.core.performance.domain.requests.types import Allocations

from .use_case import UseCase


@pytest.mark.parametrize(("status", "expected"), [(0, 0), (41, 41), (-15, 143)])
def test_forwards_request_and_reports_exit_status(status, expected):
    request = Allocations("MARKER", 5)
    calls = []

    class Operation:
        def execute(self, value):
            calls.append(value)
            return status

    assert UseCase(Operation()).run(request) == expected
    assert calls == [request]
