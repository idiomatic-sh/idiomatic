import re

from .errors import InvalidSuite


def validate_suite(selection: str, tool: bool) -> None:
    if not tool and (
        selection in {"documentation", "memory", "smoke", "python-release"}
        or re.fullmatch(
            r"crate/[a-zA-Z0-9][a-zA-Z0-9_-]*(?:,crate/[a-zA-Z0-9][a-zA-Z0-9_-]*)*,test-benches,test-bdd",
            selection,
        )
    ):
        return
    raise InvalidSuite(f"unknown unit_test suite {selection!r}")
