import pytest

from . import service
from .errors import InvalidRequest
from .types import Benchmarks


def test_ownership_is_exact():
    assert service.owns_suite("pr-perf", False)
    assert not service.owns_suite("pr-perf", True)
    assert not service.owns_suite("pr-perf,unrelated", False)
    with pytest.raises(InvalidRequest):
        Benchmarks(".", "unrelated", False, False, False, None)
