from ...interface import ReporterOutboundPort
from .adapter import JunitAdapter


def new() -> ReporterOutboundPort:
    return JunitAdapter()
