import pytest

from . import service
from .errors import InvalidRequest
from .types import Mutations


def test_ownership_is_exact():
    assert service.owns_suite("mutations/cli", True)
    assert not service.owns_suite("mutations/cli", False)
    assert not service.owns_suite("mutations/cli,unrelated", True)
    with pytest.raises(InvalidRequest):
        Mutations(".", "unrelated", False, False, False, None)
