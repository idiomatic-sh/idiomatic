from types import SimpleNamespace

from ci.core.release.outbound.tags.fixtures import contract
from ci.core.release.outbound.tags.fixtures.fake import FakeTags


def test_contract(tmp_path):
    journal = SimpleNamespace(calls=[])
    contract.check(FakeTags(journal, {"idiomatic-sh-ryo-v0.1.10"}))
    assert journal.calls
