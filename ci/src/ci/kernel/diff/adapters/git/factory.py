from __future__ import annotations

from pathlib import Path

from ...interface import DiffOutboundPort


def new(repository: Path) -> DiffOutboundPort:
    """Bind the repository without accessing it."""
    from .adapter import GitAdapter

    return GitAdapter(repository)
