from types import SimpleNamespace

from ci.core.release.domain.publish.types import Artifact, Product
from ci.core.release.outbound.smoke.fixtures import contract
from ci.core.release.outbound.smoke.fixtures.fake import FakeSmoke


def test_contract(tmp_path):
    journal = SimpleNamespace(calls=[])
    product = Product("demo", "demo", "1.0", "MIT", "", True, "demo", ())
    artifact = Artifact("source", tmp_path, "shared")
    contract.check(FakeSmoke("wheels", journal), product, [artifact], tmp_path)
    assert journal.calls
