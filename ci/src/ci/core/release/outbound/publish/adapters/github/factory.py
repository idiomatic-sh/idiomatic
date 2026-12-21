from pathlib import Path

from ci.core.release.outbound.publish.adapters.github.adapter import GithubAdapter
from ci.core.release.outbound.publish.interface import PublishOutboundPort


def new(root: Path) -> PublishOutboundPort:
    return GithubAdapter(root)
