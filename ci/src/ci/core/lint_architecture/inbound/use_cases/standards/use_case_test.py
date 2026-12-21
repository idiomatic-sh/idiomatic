import pytest
from ci.core.lint_architecture.domain.requests.types import Standards

from .use_case import UseCase


@pytest.mark.parametrize(("status", "expected"), [(0, 0), (41, 41), (-15, 143)])
def test_forwards_request_and_reports_exit_status(status, expected):
    request = Standards("projects/demo", "repository-verification", False, True, False, None)
    calls = []

    class Operation:
        def execute(self, value):
            calls.append(value)
            return status

    assert UseCase(Operation()).run(request) == expected
    assert calls == [request]
