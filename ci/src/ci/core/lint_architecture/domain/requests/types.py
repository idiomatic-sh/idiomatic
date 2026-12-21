from dataclasses import dataclass

from ci.kernel.suites.domain.types import Suite

from . import service
from .errors import InvalidRequest


@dataclass(frozen=True, slots=True)
class Compatibility:
    """Inputs for compatibility."""


@dataclass(frozen=True, slots=True)
class Standards(Suite):
    """Select a suite owned by lint_architecture."""

    def __post_init__(self):
        if not service.owns_suite(self.selection, self.tool):
            raise InvalidRequest(f"unknown lint_architecture suite {self.selection!r}")
