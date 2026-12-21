import pytest

from . import service
from .errors import InvalidRequest
from .types import Thresholds


def test_ownership_is_exact():
    assert service.owns_suite("coverage", False)
    assert not service.owns_suite("coverage", True)
    assert not service.owns_suite("coverage,unrelated", False)
    with pytest.raises(InvalidRequest):
        Thresholds(".", "unrelated", False, False, False, None)
