from dataclasses import dataclass

from ci.kernel.suites.domain.types import Suite

from . import service
from .errors import InvalidRequest


@dataclass(frozen=True, slots=True)
class Measurement:
    """Inputs for measurement."""

    scope: str


@dataclass(frozen=True, slots=True)
class Thresholds(Suite):
    """Select a suite owned by coverage."""

    def __post_init__(self):
        if not service.owns_suite(self.selection, self.tool):
            raise InvalidRequest(f"unknown coverage suite {self.selection!r}")
