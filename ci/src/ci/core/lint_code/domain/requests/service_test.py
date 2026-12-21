import pytest

from . import service
from .errors import InvalidRequest
from .types import Quality


def test_ownership_is_exact():
    assert service.owns_suite("pull-request", False)
    assert not service.owns_suite("pull-request", True)
    assert not service.owns_suite("pull-request,unrelated", False)
    with pytest.raises(InvalidRequest):
        Quality(".", "unrelated", False, False, False, None)
