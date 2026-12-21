from types import SimpleNamespace

from ci.core.release.outbound.versions.fixtures import contract
from ci.core.release.outbound.versions.fixtures.fake import FakeManifest


def test_contract(tmp_path):
    journal = SimpleNamespace(calls=[])
    contract.check(FakeManifest(journal, {"HEAD^": {"ryo": "0.2.0"}}))
    assert journal.calls
