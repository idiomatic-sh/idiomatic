from types import SimpleNamespace

from ci.core.release.outbound.registry.fixtures import contract
from ci.core.release.outbound.registry.fixtures.fake import FakeRegistry
from ci.core.release.outbound.registry.types import PublishedCrate


def test_contract() -> None:
    journal = SimpleNamespace(calls=[])
    registry = FakeRegistry(journal, {("ryo", "0.1.1"): (PublishedCrate("idiomatic-sh-ryo-sdk", "0.1.1"),)})
    contract.check(registry)
    assert journal.calls == [
        ("published_crates", "ryo", "HEAD", "9.9.9"),
        ("published_crates", "ryo", "HEAD", "0.1.1"),
        ("version_published", "idiomatic-sh-ryo-sdk", "0.1.1"),
        ("version_published", "idiomatic-sh-ryo-sdk", "9.9.9"),
        ("version_available", "idiomatic-sh-ryo-sdk", "0.1.1"),
        ("version_available", "idiomatic-sh-ryo-sdk", "9.9.9"),
        ("package_registered", "idiomatic-sh-ryo-sdk"),
        ("package_registered", "idiomatic-sh-ryo-unregistered"),
    ]
