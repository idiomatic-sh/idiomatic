from types import SimpleNamespace

from ci.core.release.domain.publish.types import Artifact, Product
from ci.core.release.outbound.publish.fixtures import contract
from ci.core.release.outbound.publish.fixtures.fake import FakePublish


def test_contract(tmp_path):
    journal = SimpleNamespace(calls=[])
    product = Product("demo", "demo", "1.0", "MIT", "", True, "demo", ())
    artifact = Artifact("source", tmp_path, "shared")
    contract.check(FakePublish("source", journal), product, artifact, True)
    assert journal.calls
