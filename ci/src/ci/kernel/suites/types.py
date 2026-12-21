from dataclasses import dataclass

from .domain.types import Suite

__all__ = ["Suite", "SuitesResult"]


@dataclass(frozen=True, slots=True)
class SuitesResult:
    status: int
