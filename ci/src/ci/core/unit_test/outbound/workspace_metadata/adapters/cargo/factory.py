from ...interface import WorkspaceMetadataOutboundPort
from .adapter import CargoAdapter


def new() -> WorkspaceMetadataOutboundPort:
    return CargoAdapter()
