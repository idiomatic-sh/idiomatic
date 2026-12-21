import pytest

from . import service
from .errors import InvalidRequest
from .types import Standards


def test_ownership_is_exact():
    assert service.owns_suite("repository-verification", False)
    assert not service.owns_suite("repository-verification", True)
    assert not service.owns_suite("repository-verification,unrelated", False)
    with pytest.raises(InvalidRequest):
        Standards(".", "unrelated", False, False, False, None)
