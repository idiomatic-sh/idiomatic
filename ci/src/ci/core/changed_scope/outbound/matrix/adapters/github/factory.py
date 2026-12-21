from ...interface import MatrixOutboundPort
from .adapter import GithubAdapter


def new() -> MatrixOutboundPort:
    return GithubAdapter()
