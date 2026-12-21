from dataclasses import dataclass

from ci.kernel.suites.domain.types import Suite

from . import service
from .errors import InvalidRequest


@dataclass(frozen=True, slots=True)
class Corpus:
    """Inputs for corpus."""

    seconds: int

    def __post_init__(self):
        if self.seconds <= 0:
            raise InvalidRequest("--seconds must be positive")


@dataclass(frozen=True, slots=True)
class Campaign(Suite):
    """Select a suite owned by fuzz."""

    def __post_init__(self):
        if not service.owns_suite(self.selection, self.tool):
            raise InvalidRequest(f"unknown fuzz suite {self.selection!r}")


@dataclass(frozen=True, slots=True)
class Outcome:
    codes: tuple[int, ...]
    artifacts: tuple[str, ...]

    def crashes(self) -> tuple[str, ...]:
        return tuple(
            path
            for path in self.artifacts
            if path.rsplit("/", 1)[-1].startswith(("crash-", "oom-", "timeout-", "leak-"))
        )

    def verdict(self) -> int:
        return next((code for code in self.codes if code), int(bool(self.crashes())))
