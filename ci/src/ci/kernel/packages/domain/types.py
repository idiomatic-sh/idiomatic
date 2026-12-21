from dataclasses import dataclass
from typing import Literal


@dataclass(frozen=True, slots=True)
class Scope:
    names: str
    target: Literal["bdd", "bench"] | None = None
