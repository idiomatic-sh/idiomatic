from dataclasses import dataclass

from ci.kernel.suites.domain.types import Suite

from . import service
from .errors import InvalidRequest


@dataclass(frozen=True, slots=True)
class Scenarios:
    """Inputs for scenarios."""

    scope: str


@dataclass(frozen=True, slots=True)
class Platform(Suite):
    """Select a suite owned by acceptance_test."""

    def __post_init__(self):
        if not service.owns_suite(self.selection, self.tool):
            raise InvalidRequest(f"unknown acceptance_test suite {self.selection!r}")
