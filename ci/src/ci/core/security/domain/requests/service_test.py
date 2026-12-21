import pytest

from . import service
from .errors import InvalidRequest
from .types import Audit


def test_ownership_is_exact():
    assert service.owns_suite("tool-audit", False)
    assert not service.owns_suite("tool-audit", True)
    assert not service.owns_suite("tool-audit,unrelated", False)
    with pytest.raises(InvalidRequest):
        Audit(".", "unrelated", False, False, False, None)
