from __future__ import annotations

from dataclasses import dataclass

from .domain.types import ChangedPath


@dataclass(frozen=True, slots=True)
class DiffResult:
    """Unique changed paths in repository byte order."""

    paths: tuple[ChangedPath, ...]
