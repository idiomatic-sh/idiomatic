from __future__ import annotations

import shutil
import subprocess
import sys
from argparse import ArgumentParser
from importlib import import_module
from pathlib import Path
from pkgutil import iter_modules
from types import SimpleNamespace

import pytest
from ci.cli.main import main
from ci.kernel.diff.domain.types import ChangedPath, DiffRange

from ci import cli, core


def test_workspace_imports() -> None:
    for feature in iter_modules(core.__path__):
        if feature.ispkg:
            for role in ("domain", "inbound", "application", "outbound"):
                import_module(f"ci.core.{feature.name}.{role}")
    for feature in iter_modules(cli.__path__):
        if feature.ispkg:
            import_module(f"ci.cli.{feature.name}.composition")
            with pytest.raises(SystemExit) as feature_help:
                main([feature.name, "--help"])
            assert feature_help.value.code == 0


def test_command_help(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    monkeypatch.setattr(cli, "__path__", [str(tmp_path)])
    with pytest.raises(SystemExit) as exit_info:
        main(["--help"])
    assert exit_info.value.code == 0
    help_text = capsys.readouterr().out
    assert "usage: ci" in help_text
    assert "No features registered." in help_text
    assert "{}" not in help_text
    with pytest.raises(SystemExit) as unknown:
        main(["unknown"])
    assert unknown.value.code == 2


def test_feature_dispatch(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    feature = tmp_path / "unit_test"
    feature.mkdir()
    (feature / "__init__.py").touch()
    monkeypatch.setattr(cli, "__path__", [str(tmp_path)])

    def configure(parser: ArgumentParser) -> None:
        parser.add_argument("--status", type=int)
        parser.set_defaults(handler=lambda args: args.status)

    command = SimpleNamespace(configure=configure, __doc__="Require 90% coverage.")
    monkeypatch.setitem(sys.modules, "ci.cli.unit_test.command", command)
    with pytest.raises(SystemExit) as root_help:
        main(["--help"])
    assert root_help.value.code == 0
    help_text = capsys.readouterr().out
    assert "unit_test" in help_text
    assert "Require 90% coverage." in help_text
    with pytest.raises(SystemExit) as feature_help:
        main(["unit_test", "--help"])
    assert feature_help.value.code == 0
    assert "usage: ci unit_test" in capsys.readouterr().out
    assert main(["unit_test", "--status", "7"]) == 7
    assert main(["unit_test", "--status", "-15"]) == 143


def test_feature_pairs() -> None:
    assert {m.name for m in iter_modules(core.__path__) if m.ispkg} == {
        m.name for m in iter_modules(cli.__path__) if m.ispkg
    }


@pytest.mark.parametrize("revision", ["", "--stat", "a..b", "a...b", "HEAD^!", "HEAD:path", "^bad"])
def test_only_individual_revisions_are_accepted(revision: str) -> None:
    with pytest.raises(ValueError):
        DiffRange(revision, "HEAD")
    with pytest.raises(ValueError):
        DiffRange("HEAD", revision)


@pytest.mark.parametrize("path", ["", "/outside", "../outside", "a/./b", "a//b", "a\0b"])
def test_changed_paths_are_repository_relative(path: str) -> None:
    with pytest.raises(ValueError):
        ChangedPath(path)


def test_every_scheduled_row_dispatches_its_declared_selection(monkeypatch: pytest.MonkeyPatch) -> None:
    from ci.cli.changed_scope.composition import build_suites, matrix

    calls = []

    def run(command, *, check, env):
        assert not check
        assert isinstance(env, dict)
        calls.append(command)
        return subprocess.CompletedProcess(command, 31)

    monkeypatch.setattr(subprocess, "run", run)
    for row in matrix().suites(build_suites().suite_rows("all")):
        assert main([row["feature"], "suite", "--hosted", "--root", row["root"], row["selector"]]) == 31
        assert calls == [
            [
                "asymptote",
                "check",
                "--format",
                "github",
                "--root",
                row["root"],
                "--tool" if "tool" in row else "--groups",
                row.get("tool", row["group"]).replace("mutations/", "mutants/"),
            ]
        ]
        calls.clear()


@pytest.mark.parametrize(
    ("path", "shared_change"),
    [
        ("ci/pyproject.toml", True),
        ("ci/uv.lock", True),
        ("ci/src/ci/kernel/products/domain/types.py", True),
        ("ci/src/ci/cli/release/command.py", False),
    ],
)
def test_workspace_trigger_parity(path, shared_change):
    from ci.core.changed_scope.domain.changes.service import Scope, classify
    from ci.core.unit_test.domain.selection.service import is_repo_workspace_trigger

    scope, owner = classify(path)
    assert owner is None
    assert scope == (Scope.CANARY if shared_change else Scope.ROOT)
    assert is_repo_workspace_trigger(path) is shared_change


def test_mandatory_consumers_reject_empty_package_sets():
    from ci.core.coverage.application.measurement import factory as measurement
    from ci.core.coverage.domain.requests.types import Measurement
    from ci.core.lint_code.application.targets import factory as targets
    from ci.core.lint_code.domain.requests.types import Targets
    from ci.core.unit_test.application.defaults import factory as defaults
    from ci.core.unit_test.domain.requests.types import Defaults
    from ci.kernel.packages.fixtures.contract import assert_mandatory_selection

    for operation, request in [
        (defaults, Defaults("empty")),
        (measurement, Measurement("empty")),
        (targets, Targets("all", "empty")),
        (targets, Targets("features", "empty")),
    ]:
        assert_mandatory_selection(
            lambda runner, selector, op=operation, inputs=request: op.new(runner, selector).execute(inputs)
        )


def test_shipped_ci_lock_upgrades_to_the_current_workflow_contract(tmp_path: Path) -> None:
    ci = Path(__file__).resolve().parents[1]
    shared = ci.parent / "tastemaker"
    workspace = tmp_path / "ci"
    subprocess.run(["git", "init", "--quiet"], cwd=tmp_path, check=True)
    shutil.copytree(ci / "tastemaker", workspace / "tastemaker")
    shutil.copy(ci / "tastemaker.toml", workspace)
    shutil.copy(ci / "tests/fixtures/ci-0.3.11/tastemaker.lock", workspace)
    for definition in ("specs/ci", "templates/tastemaker-lock"):
        shutil.copytree(shared / definition, tmp_path / "tastemaker" / definition)
    shutil.copy(shared / "package.toml", tmp_path / "tastemaker")
    subprocess.run(["tm", "update", "ci"], cwd=workspace, check=True)
    assert (workspace / "tastemaker.lock").read_bytes() == (ci / "tastemaker.lock").read_bytes()
