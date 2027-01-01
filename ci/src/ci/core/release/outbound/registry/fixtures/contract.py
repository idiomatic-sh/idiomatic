from ci.core.release.outbound.registry.interface import RegistryOutboundPort
from ci.core.release.outbound.registry.types import PublishedCrate


def check(port: RegistryOutboundPort) -> None:
    assert port.published_crates("ryo", "HEAD", "9.9.9") == ()
    assert port.published_crates("ryo", "HEAD", "0.1.1") == (PublishedCrate("idiomatic-sh-ryo-sdk", "0.1.1"),)
    assert port.version_published("idiomatic-sh-ryo-sdk", "0.1.1") is True
    assert port.version_published("idiomatic-sh-ryo-sdk", "9.9.9") is False
    assert port.version_available("idiomatic-sh-ryo-sdk", "0.1.1") is True
    assert port.version_available("idiomatic-sh-ryo-sdk", "9.9.9") is False
    assert port.package_registered("idiomatic-sh-ryo-sdk") is True
    assert port.package_registered("idiomatic-sh-ryo-unregistered") is False
