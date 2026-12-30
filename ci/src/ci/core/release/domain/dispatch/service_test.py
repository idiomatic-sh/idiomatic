import pytest

from ci.core.release.domain.dispatch import service
from ci.core.release.domain.dispatch.errors import Refused
from ci.core.release.domain.dispatch.types import Request


def test_refuse_blank_revision_before_dispatch():
    with pytest.raises(Refused, match="commit SHA"):
        service.validate(Request("ryo", " "))


def test_check_product_after_revision():
    with pytest.raises(Refused, match="unknown product"):
        service.validate(Request("unknown", "abc"))


def test_known_product_with_revision_is_valid():
    assert service.validate(Request("ryo", "abc123")) is None
    assert service.validate(Request("instrumentation", "abc123")) is None
