from ci.core.release.outbound.references.interface import ReferencesOutboundPort


def check(
    port: ReferencesOutboundPort,
):
    assert port.tag_for_commit("ryo", "2222222") == "idiomatic-sh-ryo-v0.2.0"
    assert port.tag_for_commit("ryo", "3333333") is None
