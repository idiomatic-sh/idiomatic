from dataclasses import dataclass

from ci.kernel.suites.domain.types import Suite

from . import service
from .errors import InvalidRequest


@dataclass(frozen=True, slots=True)
class Dependencies:
    """Inputs for dependencies."""


@dataclass(frozen=True, slots=True)
class Audit(Suite):
    """Select a suite owned by security."""

    def __post_init__(self):
        if not service.owns_suite(self.selection, self.tool):
            raise InvalidRequest(f"unknown security suite {self.selection!r}")
