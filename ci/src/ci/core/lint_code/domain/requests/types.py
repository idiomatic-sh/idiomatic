from dataclasses import dataclass

from ci.kernel.suites.domain.types import Suite

from . import service
from .errors import InvalidRequest


@dataclass(frozen=True, slots=True)
class Diagnostics:
    """Inputs for diagnostics."""

    self_test: bool


@dataclass(frozen=True, slots=True)
class Messages:
    """Inputs for messages."""

    event: str


@dataclass(frozen=True, slots=True)
class Targets:
    """Inputs for targets."""

    mode: str
    scope: str

    def __post_init__(self):
        if self.mode not in ("all", "features"):
            raise InvalidRequest(f"unknown target mode {self.mode!r}")


@dataclass(frozen=True, slots=True)
class Quality(Suite):
    """Select a suite owned by lint_code."""

    def __post_init__(self):
        if not service.owns_suite(self.selection, self.tool):
            raise InvalidRequest(f"unknown lint_code suite {self.selection!r}")
