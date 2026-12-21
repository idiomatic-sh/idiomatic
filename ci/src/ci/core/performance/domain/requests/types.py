from dataclasses import dataclass
from pathlib import Path

from ci.kernel.suites.domain.types import Suite

from . import service
from .errors import InvalidRequest


@dataclass(frozen=True, slots=True)
class Timings:
    """Inputs for timings."""

    base: str | None
    reference: Path | None
    package: str | None
    case: str | None
    target_root: Path | None

    def __post_init__(self):
        if self.case and not self.package:
            raise InvalidRequest("--case requires --package")


@dataclass(frozen=True, slots=True)
class Allocations:
    """Inputs for allocations."""

    marker: str
    count: int


@dataclass(frozen=True, slots=True)
class Benches:
    """Inputs for benches."""

    scope: str


@dataclass(frozen=True, slots=True)
class Benchmarks(Suite):
    """Select a suite owned by performance."""

    def __post_init__(self):
        if not service.owns_suite(self.selection, self.tool):
            raise InvalidRequest(f"unknown performance suite {self.selection!r}")
