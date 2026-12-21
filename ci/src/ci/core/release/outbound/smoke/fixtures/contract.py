from ci.core.release.outbound.smoke.interface import SmokeOutboundPort


def check(port: SmokeOutboundPort, product, artifacts, into):
    assert port.smoke(product, artifacts, into) is None
