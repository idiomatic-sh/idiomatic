from ci.core.changed_scope.outbound.builds.interface import BuildsOutboundPort


def check(port: BuildsOutboundPort, product, expected):
    assert port.built_on(product) == expected
