"""Package and target selection for the portable Cargo checks."""

import json
import subprocess

import pytest

from ci.cli.main import main
from ci.kernel.packages.adapters.cargo import adapter as cargo_scope

OPERATIONS = {
    "test-bdd": "acceptance_test scenarios",
    "test-default": "unit_test defaults",
    "coverage": "coverage measurement",
    "hack": "lint_code targets features",
    "check-all-targets": "lint_code targets all",
}


@pytest.fixture
def workspace(monkeypatch):
    def metadata(command):
        assert command == ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"]
        return json.dumps(
            {
                "workspace_members": ["app", "leaf", "other"],
                "packages": [
                    {
                        "id": "app",
                        "name": "demo",
                        "manifest_path": "cli/Cargo.toml",
                        "targets": [{"kind": ["test"], "name": "bdd"}],
                    },
                    {
                        "id": "leaf",
                        "name": "demo-css",
                        "manifest_path": "adapters/css/Cargo.toml",
                        "targets": [{"kind": ["bin"], "name": "bdd"}, {"kind": ["test"], "name": "unit"}],
                    },
                    {
                        "id": "other",
                        "name": "other-app",
                        "manifest_path": "other/Cargo.toml",
                        "targets": [{"kind": ["test"], "name": "bdd"}],
                    },
                    {"id": "dependency", "name": "external"},
                ],
            }
        )

    monkeypatch.setattr(subprocess, "check_output", metadata)


@pytest.mark.parametrize("scope", [None, "", "  "])
@pytest.mark.parametrize(
    ("tool", "expected"),
    [
        ("coverage", ["cargo", "llvm-cov", "nextest", "--workspace", "--all-features", "--locked"]),
        ("hack", ["cargo", "hack", "check", "--workspace", "--each-feature", "--locked"]),
        ("check-all-targets", ["cargo", "check", "--workspace", "--all-targets", "--locked"]),
        (
            "test-default",
            ["cargo", "nextest", "run", "--workspace", "--locked", "--failure-output", "immediate-final"],
        ),
        ("test-bdd", ["cargo", "test", "--workspace", "--locked", "--all-features", "--test", "bdd"]),
    ],
)
def test_workspace_needs_no_metadata_and_preserves_failure(tmp_path, monkeypatch, scope, tool, expected):
    monkeypatch.chdir(tmp_path)
    if scope is None:
        monkeypatch.delenv("CI_PACKAGES", raising=False)
    else:
        monkeypatch.setenv("CI_PACKAGES", scope)

    def run(command, **kwargs):
        assert command == expected
        return subprocess.CompletedProcess(command, 101)

    monkeypatch.setattr(subprocess, "run", run)
    assert main(OPERATIONS[tool].split()) == 101


@pytest.mark.parametrize(
    ("tool", "expected"),
    [
        ("coverage", ["cargo", "llvm-cov", "nextest", "-p", "demo-css", "-p", "demo", "--all-features", "--locked"]),
        ("hack", ["cargo", "hack", "check", "-p", "demo-css", "-p", "demo", "--each-feature", "--locked"]),
        ("check-all-targets", ["cargo", "check", "-p", "demo-css", "-p", "demo", "--all-targets", "--locked"]),
        (
            "test-default",
            [
                "cargo",
                "nextest",
                "run",
                "-p",
                "demo-css",
                "-p",
                "demo",
                "--locked",
                "--failure-output",
                "immediate-final",
            ],
        ),
        ("test-bdd", ["cargo", "test", "-p", "demo", "--locked", "--all-features", "--test", "bdd"]),
    ],
)
def test_scoped_commands_resolve_names_once_and_filter_bdd(tmp_path, monkeypatch, workspace, tool, expected):
    monkeypatch.chdir(tmp_path)
    monkeypatch.setenv("CI_PACKAGES", "demo-css, cli, css")

    def run(command, **kwargs):
        assert command == expected
        return subprocess.CompletedProcess(command, 37)

    monkeypatch.setattr(subprocess, "run", run)
    assert main(OPERATIONS[tool].split()) == 37


def test_skips_only_when_selected_members_lack_a_bdd_test(monkeypatch, workspace, capsys):
    monkeypatch.setenv("CI_PACKAGES", "css")
    monkeypatch.setattr(subprocess, "run", lambda *a, **kw: pytest.fail("unexpected cargo test"))
    assert main(OPERATIONS["test-bdd"].split()) == 0
    assert "No bdd targets for CI_PACKAGES=css" in capsys.readouterr().err


@pytest.mark.parametrize("scope", ["external", "css,missing", "css,", "*"])
def test_unknown_packages_are_errors_even_for_optional_targets(monkeypatch, workspace, scope):
    monkeypatch.setenv("CI_PACKAGES", scope)
    with pytest.raises(SystemExit, match="unknown workspace package"):
        main(OPERATIONS["test-bdd"].split())


def test_ambiguous_short_name_is_rejected_and_exact_name_wins():
    packages = {name: {"manifest_path": f"{name}/Cargo.toml"} for name in ("one-core", "two-core")}
    with pytest.raises(SystemExit, match="ambiguous workspace package"):
        cargo_scope.resolve("core", packages)
    assert cargo_scope.resolve("core", {**packages, "core": {}}) == "core"


def test_metadata_failure_cannot_skip_tests(monkeypatch):
    def fail(command):
        raise subprocess.CalledProcessError(101, command)

    monkeypatch.setenv("CI_PACKAGES", "css")
    monkeypatch.setattr(subprocess, "check_output", fail)
    with pytest.raises(SystemExit) as error:
        main(OPERATIONS["test-bdd"].split())
    assert error.value.code == 101
