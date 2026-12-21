"""Repository-relative names and the two revisions to compare."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True, slots=True)
class ChangedPath:
    """A repository path, preserving whitespace and the repository's slash separators."""

    value: str

    def __post_init__(self) -> None:
        if "\0" in self.value or any(part in ("", ".", "..") for part in self.value.split("/")):
            raise ValueError("Expected a repository-relative path")


@dataclass(frozen=True, slots=True)
class DiffRange:
    """Two individual revisions, never options, pathspecs or range expressions."""

    base: str
    head: str

    def __post_init__(self) -> None:
        for revision in (self.base, self.head):
            if (
                not revision
                or revision.startswith(("-", "^"))
                or any(token in revision for token in ("..", "^!", "^@", "^-"))
                or any(char in revision for char in "\0: \t\r\n")
            ):
                raise ValueError("Expected a single revision")
