from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class Changes:
    root: Path
    paths: tuple[str, ...]
    workspace_inputs: frozenset[str] = frozenset()
