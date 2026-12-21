from types import SimpleNamespace

from ci.core.release.domain.publish.types import Product
from ci.core.release.outbound.build.fixtures import contract
from ci.core.release.outbound.build.fixtures.fake import FakeBuild


def test_contract(tmp_path):
    journal = SimpleNamespace(calls=[])
    product = Product("demo", "demo", "1.0", "MIT", "", True, "demo", ())
    contract.check(FakeBuild("source", journal), product, "shared", tmp_path, "source")
    assert journal.calls
