import pytest

from ci.core.release.domain.tag import service
from ci.core.release.domain.tag.errors import Refused
from ci.core.release.domain.tag.types import Request


def test_tag_includes_exact_workspace_version():
    assert service.propose(Request("HEAD", "ryo", False), "0.1.0") == "idiomatic-sh-ryo-v0.1.0"


def test_missing_workspace_version_refused():
    with pytest.raises(Refused, match="no workspace version"):
        service.propose(Request("HEAD", "ryo", False), None)


def test_standalone_crate_release_is_validated_and_tagged():
    assert service.validate("instrumentation") is None
    assert service.propose(Request("HEAD", "instrumentation", False), "0.1.1") == "idiomatic-sh-instrumentation-v0.1.1"
