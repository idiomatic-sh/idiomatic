from pathlib import Path

import pytest
from ci.core.unit_test.domain.requests.types import Affected, Outcome
from ci.core.unit_test.domain.selection.types import Package, Workspace
from ci.core.unit_test.outbound.diff.fixtures.fake import FakeDiff
from ci.core.unit_test.outbound.diff.types import Changes
from ci.core.unit_test.outbound.reporter.fixtures.fake import FakeReporter
from ci.core.unit_test.outbound.runner.fixtures.fake import FakeRunner
from ci.core.unit_test.outbound.workspace_metadata.fixtures.fake import (
    FakeWorkspaceMetadata,
)

from .service import Service


def test_selected_dependents_run_once_and_publish_failure():
    root = Path("/repo")
    table = Package(root / "table", "table")
    helper = Package(root / "helper", None, (table.directory,))
    query = Package(root / "query", "query", (helper.directory,))
    diff = FakeDiff(Changes(root, ("table/lib.rs", "table/test.rs")))
    metadata = FakeWorkspaceMetadata(Workspace(root, (query, helper, table, Package(root / "other", "other"))))
    runner = FakeRunner(Outcome(100, b"failed"))
    reporter = FakeReporter()
    service = Service(diff, metadata, runner, reporter)
    assert service.execute(Affected("base", False, False, True, None, ("--fail-fast",))) == 100
    assert diff.calls == [("base", None)]
    assert runner.plans[0].direct == ("table",)
    assert runner.plans[0].packages == ("query", "table")
    assert runner.calls == [(("run", "query", "table", "--fail-fast"), True)]
    assert reporter.reports == [b"failed"]


@pytest.mark.parametrize(
    "path,mode",
    [
        ("ci/pyproject.toml", "workspace"),
        ("ci/uv.lock", "workspace"),
        ("ci/src/ci/kernel/products/domain/types.py", "workspace"),
        ("ci/src/ci/core/coverage/application/measurement/service_test.py", "skip"),
        ("ci/src/ci/cli/changed_scope/changes_test.py", "skip"),
        ("ci/src/ci/cli/release/command.py", "skip"),
        ("ci/src/ci/core/release/application/tag/service.py", "skip"),
        ("projects/demo/docs/readme.md", "skip"),
        ("projects/demo/config.toml", "workspace"),
    ],
)
def test_shared_inputs_and_release_routing(path, mode):
    root = Path("/repo")
    diff = FakeDiff(Changes(root, (path,)))
    metadata = FakeWorkspaceMetadata(
        Workspace(root / "projects/demo", (Package(root / "projects/demo/member", "member"),))
    )
    runner = FakeRunner(Outcome(0, None))
    reporter = FakeReporter()
    service = Service(diff, metadata, runner, reporter)
    assert service.execute(Affected(None, False, True, True, None, ())) == 0
    assert reporter.announcements[0][0].mode == mode
    assert runner.calls == []
    assert reporter.reports == [b"empty"]


def test_explicit_all_runs_workspace_without_metadata():
    diff = FakeDiff(Changes(Path("/repo"), ()))
    metadata = FakeWorkspaceMetadata(Workspace(Path("/repo"), ()))
    runner = FakeRunner(Outcome(17, None))
    reporter = FakeReporter()
    service = Service(diff, metadata, runner, reporter)
    assert service.execute(Affected(None, True, False, False, None, ())) == 17
    assert diff.calls == []
    assert metadata.calls == 0
    assert runner.plans[0].mode == "workspace"
    assert runner.calls == [(("run",), False)]
    assert reporter.reports == []


def test_empty_diff_skips_but_failure_propagates():
    from ci.core.unit_test.outbound.diff.errors import DiffError

    class BrokenDiff:
        def changes(self, base, files):
            raise DiffError("comparison failed")

    request = Affected(None, False, False, False, None, ())
    metadata = FakeWorkspaceMetadata(Workspace(Path("/repo"), ()))
    runner = FakeRunner(Outcome(17, None))
    reporter = FakeReporter()
    assert Service(FakeDiff(Changes(Path("/repo"), ())), metadata, runner, reporter).execute(request) == 0
    assert reporter.announcements[0][0].mode == "skip"
    with pytest.raises(DiffError, match="comparison failed"):
        Service(BrokenDiff(), metadata, runner, reporter).execute(request)
    assert metadata.calls == 0
    assert runner.calls == []
