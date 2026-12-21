import pytest

from ci.core.release.domain.tag import service
from ci.core.release.domain.tag.errors import Refused
from ci.core.release.domain.tag.types import Request


def test_tag_includes_exact_workspace_version():
    assert service.propose(Request("HEAD", "ryo", False), "0.1.0") == "idiomatic-sh-ryo-v0.1.0"


def test_missing_workspace_version_refused():
    with pytest.raises(Refused, match="no workspace version"):
        service.propose(Request("HEAD", "ryo", False), None)
