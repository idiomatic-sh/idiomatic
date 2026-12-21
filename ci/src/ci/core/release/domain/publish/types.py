from __future__ import annotations

import dataclasses
from pathlib import Path

SHARED = "shared"


@dataclasses.dataclass(frozen=True)
class Product:
    """A shipped product, as its manifests describe it."""

    name: str
    package: str
    version: str
    license: str
    repository: str
    publishable: bool
    command: str | None
    targets: tuple[str, ...]
    reports_providers: bool = False


@dataclasses.dataclass(frozen=True)
class Artifact:
    """One package a registry's build made: for one target, or `SHARED` by every target."""

    registry: str
    path: Path
    scope: str


@dataclasses.dataclass(frozen=True)
class Request:
    """What one run of the job is asked to do: the products (every shipped one when none
    is named), whether to dry-run, a scratch directory and the ref that started the run."""

    products: tuple[str, ...]
    dry_run: bool
    scratch: Path
    ref: str
