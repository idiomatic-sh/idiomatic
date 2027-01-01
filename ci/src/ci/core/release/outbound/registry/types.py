from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True, slots=True)
class PublishedCrate:
    """One owned publishable crate whose version is already published on the registry."""

    name: str
    version: str
