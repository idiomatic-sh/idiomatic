from pathlib import Path

from ci.core.release.outbound.tags.adapters.github.adapter import GithubAdapter
from ci.core.release.outbound.tags.interface import TagsOutboundPort


def new(root: Path) -> TagsOutboundPort:
    return GithubAdapter(root)
