from ci.core.changed_scope.outbound.manifest.interface import ManifestOutboundPort


def check(port: ManifestOutboundPort, product, expected):
    assert port.named(product) == expected
