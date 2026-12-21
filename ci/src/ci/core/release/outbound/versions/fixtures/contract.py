from ci.core.release.outbound.versions.interface import VersionsOutboundPort


def check(
    port: VersionsOutboundPort,
):
    assert port.version("ryo", "HEAD^") == "0.2.0"
