from dataclasses import dataclass

from ci.kernel.suites.domain.types import Suite


@dataclass(frozen=True, slots=True)
class Affected:
    """Inputs for affected."""

    base: str | None
    all: bool
    dry_run: bool
    report: bool
    files: tuple[str, ...] | None
    extra: tuple[str, ...]


@dataclass(frozen=True, slots=True)
class Results:
    """Inputs for results."""

    kind: str
    arguments: tuple[str, ...]


@dataclass(frozen=True, slots=True)
class Defaults:
    """Inputs for defaults."""

    scope: str


@dataclass(frozen=True, slots=True)
class Tests(Suite):
    """Select a suite owned by unit_test."""

    def __post_init__(self):

        from .service import validate_suite

        validate_suite(self.selection, self.tool)


@dataclass(frozen=True, slots=True)
class Outcome:
    status: int
    report: bytes | None
