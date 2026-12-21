from ci.core.release.outbound.build.interface import BuildOutboundPort


def check(port: BuildOutboundPort, product, scope, into, registry):
    artifacts = port.build(product, scope, into)
    assert len(artifacts) == 1
    assert artifacts[0].scope == scope and artifacts[0].registry == registry
    return artifacts
