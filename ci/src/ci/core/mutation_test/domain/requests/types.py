from dataclasses import dataclass

from ci.kernel.suites.domain.types import Suite

from . import service
from .errors import InvalidRequest


@dataclass(frozen=True, slots=True)
class Mutations(Suite):
    """Select a suite owned by mutation_test."""

    def __post_init__(self):
        if not service.owns_suite(self.selection, self.tool):
            raise InvalidRequest(f"unknown mutation_test suite {self.selection!r}")


@dataclass(frozen=True, slots=True)
class Campaign:
    packages: tuple[str, ...]
    output: str
    in_place: bool
    shard: str | None
