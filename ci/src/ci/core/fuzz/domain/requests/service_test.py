import pytest

from . import service
from .errors import InvalidRequest
from .types import Campaign


def test_ownership_is_exact():
    assert service.owns_suite("fuzz", False)
    assert not service.owns_suite("fuzz", True)
    assert not service.owns_suite("fuzz,unrelated", False)
    with pytest.raises(InvalidRequest):
        Campaign(".", "unrelated", False, False, False, None)
