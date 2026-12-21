from dataclasses import dataclass

from .domain.types import Revision


@dataclass(frozen=True, slots=True)
class ContextResult:
    revision: Revision
    event: str
    output: str
