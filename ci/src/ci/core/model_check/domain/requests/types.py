from dataclasses import dataclass

from ci.kernel.suites.domain.types import Suite

from . import service
from .errors import InvalidRequest


@dataclass(frozen=True, slots=True)
class Proofs:
    """Inputs for proofs."""


@dataclass(frozen=True, slots=True)
class Verification(Suite):
    """Select a suite owned by model_check."""

    def __post_init__(self):
        if not service.owns_suite(self.selection, self.tool):
            raise InvalidRequest(f"unknown model_check suite {self.selection!r}")


@dataclass(frozen=True, slots=True)
class Evidence:
    status: int
    verified: bool

    def verdict(self) -> int:
        """A successful process still needs evidence of a completed proof."""
        return self.status or int(not self.verified)
