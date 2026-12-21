"""The same two trees and independent expectations for every diff provider."""

from __future__ import annotations

import pytest

from ..domain.types import ChangedPath, DiffRange
from ..errors import DiffError
from ..interface import DiffOutboundPort
from ..types import DiffResult

BASE = {"old": b"move", "keep": b"same", "edit": b"before", "deleted": b""}
HEAD = {"new": b"move", "keep": b"same", "edit": b"after", "dir/café file": b""}


def assert_contract(port: DiffOutboundPort) -> None:
    expected = DiffResult(
        (
            ChangedPath("deleted"),
            ChangedPath("dir/café file"),
            ChangedPath("edit"),
            ChangedPath("new"),
            ChangedPath("old"),
        )
    )
    assert port.diff(DiffRange("before", "after")) == expected
    assert port.diff(DiffRange("after", "after")) == DiffResult(())
    with pytest.raises(DiffError):
        port.diff(DiffRange("missing", "after"))
    with pytest.raises(DiffError):
        port.diff(DiffRange("before", "missing"))
    assert port.diff(DiffRange("after", "before")) == expected

    assert port.branch_changes(DiffRange("before", "after")) == (
        ("D", "deleted"),
        ("A", "dir/café file"),
        ("M", "edit"),
        ("A", "new"),
        ("D", "old"),
    )
    with pytest.raises(DiffError):
        port.branch_changes(DiffRange("missing", "after"))
