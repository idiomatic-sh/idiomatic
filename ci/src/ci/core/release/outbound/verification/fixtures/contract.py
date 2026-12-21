from ci.core.release.outbound.verification.interface import VerificationOutboundPort


def check(
    port: VerificationOutboundPort,
):
    assert port.products("HEAD") == port.products("HEAD", require_tip=True) == {"ryo", "asymptote"}
