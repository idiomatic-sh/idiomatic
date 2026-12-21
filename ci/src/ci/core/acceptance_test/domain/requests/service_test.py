import pytest

from . import service
from .errors import InvalidRequest
from .types import Platform


def test_ownership_is_exact():
    assert service.owns_suite("cross-os", False)
    assert not service.owns_suite("cross-os", True)
    assert not service.owns_suite("cross-os,unrelated", False)
    with pytest.raises(InvalidRequest):
        Platform(".", "unrelated", False, False, False, None)
