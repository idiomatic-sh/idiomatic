from dataclasses import dataclass


@dataclass(frozen=True, slots=True)
class Suite:
    """A single workspace selection and its reporting options."""

    root: str
    selection: str
    tool: bool
    hosted: bool
    timings: bool
    diff: str | None
