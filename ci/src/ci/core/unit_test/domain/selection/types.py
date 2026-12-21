from dataclasses import dataclass
from pathlib import Path
from typing import Literal


@dataclass(frozen=True)
class Package:
    directory: Path
    member: str | None
    dependencies: tuple[Path, ...] = ()
    testable: bool = True


@dataclass(frozen=True)
class Workspace:
    root: Path
    packages: tuple[Package, ...]


@dataclass(frozen=True)
class Selection:
    mode: Literal["skip", "workspace", "packages"]
    packages: tuple[str, ...]
    direct: tuple[str, ...]
    reason: str
