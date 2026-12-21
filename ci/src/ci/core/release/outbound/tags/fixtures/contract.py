from ci.core.release.outbound.tags.interface import TagsOutboundPort


def check(
    port: TagsOutboundPort,
):
    assert not port.exists("idiomatic-sh-ryo-v0.1.1")
    assert port.exists("idiomatic-sh-ryo-v0.1.10")
