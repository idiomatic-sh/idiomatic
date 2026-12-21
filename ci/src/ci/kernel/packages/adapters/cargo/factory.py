from ...interface import PackagesOutboundPort


def new() -> PackagesOutboundPort:
    from .adapter import CargoAdapter

    return CargoAdapter()
