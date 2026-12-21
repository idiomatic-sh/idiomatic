import pytest

from . import service
from .errors import InvalidRequest
from .types import Verification


def test_ownership_is_exact():
    assert service.owns_suite("model-check", False)
    assert not service.owns_suite("model-check", True)
    assert not service.owns_suite("model-check,unrelated", False)
    with pytest.raises(InvalidRequest):
        Verification(".", "unrelated", False, False, False, None)
