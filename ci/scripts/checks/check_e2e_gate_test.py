"""Unit and integration tests for `ci/scripts/checks/check_e2e_gate.py`."""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

import pytest

from ci.scripts.checks import check_e2e_gate

REPO_ROOT = Path(__file__).resolve().parents[3]


def test_runner_direct_path_deps_reads_real_manifest() -> None:
    deps = check_e2e_gate.runner_direct_path_deps(REPO_ROOT / "tools/perf/e2e-gate/runner/Cargo.toml")
    rel_deps = {dep.relative_to(REPO_ROOT).as_posix() for dep in deps}
    assert rel_deps == {
        "projects/ryo/crates/edges/sdk",
        "projects/ryo/crates/languages/interface",
        "projects/ryo/crates/languages/adapters/css",
        "projects/ryo/crates/languages/adapters/go",
        "projects/ryo/crates/languages/adapters/html",
        "projects/ryo/crates/languages/adapters/json",
        "projects/ryo/crates/languages/adapters/markdown",
        "projects/ryo/crates/languages/adapters/python",
        "projects/ryo/crates/languages/adapters/rust",
        "projects/ryo/crates/languages/adapters/toml",
        "projects/ryo/crates/languages/adapters/typescript",
        "projects/ryo/crates/kernel/ryoql",
        "projects/ryo/crates/workflows/query",
        "tools/perf/instrumentation/interface",
    }


def test_decide_triggers_on_direct_and_transitive_deps_and_skips_unrelated_adapters(tmp_path: Path) -> None:
    ws = tmp_path / "projects/ryo"
    sdk = ws / "crates/edges/sdk"
    table = ws / "crates/kernel/table/interface"
    css = ws / "crates/languages/adapters/css"
    inst = tmp_path / "tools/perf/instrumentation/interface"

    members = (sdk, table, css)
    watched = (sdk, table, inst)

    for triggering in (
        "tools/perf/e2e-gate/e2e-gate.py",
        "tools/perf/e2e-gate/runner/src/main.rs",
        "projects/ryo/crates/edges/sdk/src/lib.rs",
        "projects/ryo/crates/kernel/table/interface/src/lib.rs",
        "tools/perf/instrumentation/interface/src/lib.rs",
        "projects/ryo/Cargo.toml",
        "projects/ryo/Cargo.lock",
        "projects/ryo/asymptote.toml",
        "ci/scripts/checks/check_e2e_gate.py",
        ".github/workflows/check.yml",
        "rust-toolchain.toml",
    ):
        decision = check_e2e_gate.decide(tmp_path, ws, members, watched, [triggering])
        assert decision.should_run, triggering

    for skipped in (
        "projects/ryo/crates/languages/adapters/css/src/lib.rs",
        "projects/ryo/README.md",
        "projects/ryo/.asymptote/operations/abc.lock",
        "projects/tastemaker/cli/src/main.rs",
    ):
        decision = check_e2e_gate.decide(tmp_path, ws, members, watched, [skipped])
        assert not decision.should_run, skipped


def test_rewrite_manifest_resolves_relative_paths_without_touching_source_tree(tmp_path: Path) -> None:
    runner_dir = tmp_path / "tools/perf/e2e-gate/runner"
    runner_dir.mkdir(parents=True)
    raw = (
        '[dependencies]\n'
        'ryo = { package = "idiomatic-sh-ryo-sdk", path = "../../../../projects/ryo/crates/edges/sdk" }\n'
        '[[bin]]\n'
        'name = "e2e-shootout"\n'
        'path = "src/main.rs"\n'
    )
    rewritten = check_e2e_gate.rewrite_manifest_for_scratch(raw, runner_dir)
    expected_sdk = (tmp_path / "projects/ryo/crates/edges/sdk").resolve().as_posix()
    expected_bin = (runner_dir / "src/main.rs").resolve().as_posix()
    assert f'path = "{expected_sdk}"' in rewritten
    assert f'path = "{expected_bin}"' in rewritten


def test_dry_run_against_real_ryo_workspace_watches_sdk_and_skips_cli() -> None:
    script = REPO_ROOT / "ci/scripts/checks/check_e2e_gate.py"
    for path in (
        "projects/ryo/crates/edges/sdk/src/lib.rs",
        "projects/ryo/crates/kernel/table/interface/src/lib.rs",
        "projects/ryo/crates/languages/adapters/rust/src/lib.rs",
        "projects/ryo/crates/languages/adapters/css/src/lib.rs",
        "tools/perf/instrumentation/interface/src/lib.rs",
        "tools/perf/e2e-gate/e2e-gate.py",
    ):
        done = subprocess.run(
            [sys.executable, str(script), "--dry-run", "--files", path],
            cwd=REPO_ROOT / "projects/ryo",
            capture_output=True,
            text=True,
            check=False,
        )
        assert done.returncode == 0, done.stderr
        assert "; running" in done.stdout, (path, done.stdout)

    skipped = subprocess.run(
        [sys.executable, str(script), "--dry-run", "--files", "projects/ryo/crates/edges/cli/src/main.rs"],
        cwd=REPO_ROOT / "projects/ryo",
        capture_output=True,
        text=True,
        check=False,
    )
    assert skipped.returncode == 0, skipped.stderr
    assert "; skipping" in skipped.stdout, skipped.stdout


@pytest.mark.parametrize("status", [0, 101])
def test_runs_runner_tests_offline_and_propagates_their_status(monkeypatch: pytest.MonkeyPatch, status: int) -> None:
    workspace = REPO_ROOT / "projects/ryo"
    runner = REPO_ROOT / "tools/perf/e2e-gate/runner"
    manifests: list[Path] = []

    def run(command: list[str], *, cwd: Path, check: bool) -> subprocess.CompletedProcess[str]:
        assert cwd == workspace
        assert not check
        assert command[:2] == ["cargo", "test"]
        assert "--offline" in command
        assert "--all-targets" in command
        manifest = Path(command[command.index("--manifest-path") + 1])
        assert manifest.parent != runner
        assert (runner / "src/main.rs").as_posix() in manifest.read_text(encoding="utf-8")
        assert manifest.with_name("Cargo.lock").read_bytes() == (workspace / "Cargo.lock").read_bytes()
        manifests.append(manifest)
        return subprocess.CompletedProcess(command, status)

    monkeypatch.setattr(subprocess, "run", run)
    assert check_e2e_gate.run_checks(REPO_ROOT, workspace) == status
    assert len(manifests) == 1
    assert not manifests[0].exists()
