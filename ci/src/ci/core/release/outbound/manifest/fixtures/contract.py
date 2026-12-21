from ci.core.release.outbound.manifest.interface import ManifestOutboundPort


def check(port: ManifestOutboundPort, name, package):
    assert name in port.shipped()
    assert port.read(name).package == package
