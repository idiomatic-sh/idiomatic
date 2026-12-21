from ...interface import SuitesOutboundPort


def new() -> SuitesOutboundPort:
    from .adapter import AsymptoteAdapter

    return AsymptoteAdapter()
