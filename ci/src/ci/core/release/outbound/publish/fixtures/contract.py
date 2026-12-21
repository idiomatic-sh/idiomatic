from ci.core.release.outbound.publish.interface import PublishOutboundPort


def check(port: PublishOutboundPort, product, artifact, dry_run):
    assert port.publish(product, artifact, dry_run) is None
