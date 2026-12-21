import os

from ...interface import ContextOutboundPort
from .adapter import GithubAdapter


def new() -> ContextOutboundPort:
    return GithubAdapter(os.environ)
