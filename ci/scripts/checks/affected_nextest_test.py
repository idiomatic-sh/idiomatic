"""Unit and integration tests for `ci/scripts/checks/affected_nextest.py`."""

from __future__ import annotations

import importlib.util
import subprocess
import sys
from pathlib import Path

from ci.changes.use_case import shared as is_shared_change

SPEC = importlib.util.spec_from_file_location("affected_nextest", Path(__file__).with_name("affected_nextest.py"))
assert SPEC is not None and SPEC.loader is not None
affected = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = affected
SPEC.loader.exec_module(affected)

REPO_ROOT = Path(__file__).resolve().parents[3]


def _pkg(
    repo: Path,
    name: str,
    rel_dir: str,
    deps: list[dict[str, object]] | None = None,
    *,
    testable: bool = True,
) -> dict[str, object]:
    manifest = repo / rel_dir / "Cargo.toml"
    targets = (
        [{"name": name, "kind": ["lib"], "test": True}]
        if testable
        else [{"name": "npm", "kind": ["test"], "test": False}]
    )
    return {
        "id": f"path+file://{manifest.parent}#{name}@0.1.0",
        "name": name,
        "manifest_path": str(manifest),
        "dependencies": deps or [],
        "targets": targets,
    }


def _ryo_like_graph(tmp_path: Path) -> affected.WorkspaceGraph:
    """Synthetic workspace mirroring Ryo's dependency layers, external path dep, and distribution crate."""
    ws = tmp_path / "projects/ryo"
    ext_inst = tmp_path / "tools/perf/instrumentation/interface"
    packages = [
        _pkg(tmp_path, "ryo-table", "projects/ryo/crates/kernel/table/interface"),
        _pkg(tmp_path, "ryo-store", "projects/ryo/crates/kernel/table/adapters/store", [{"name": "ryo-table", "kind": None}]),
        _pkg(
            tmp_path,
            "ryo-operators",
            "projects/ryo/crates/kernel/operators",
            [{"name": "ryo-table", "kind": None}, {"name": "idiomatic-instrumentation", "kind": None, "path": str(ext_inst)}],
        ),
        _pkg(tmp_path, "ryo-plan", "projects/ryo/crates/kernel/plan", [{"name": "ryo-operators", "kind": None}]),
        _pkg(tmp_path, "ryo-programs", "projects/ryo/crates/kernel/programs", [{"name": "ryo-plan", "kind": None}]),
        _pkg(tmp_path, "ryo-language", "projects/ryo/crates/languages/interface", [{"name": "ryo-table", "kind": None}]),
        _pkg(tmp_path, "ryo-python", "projects/ryo/crates/languages/adapters/python", [{"name": "ryo-language", "kind": None}]),
        _pkg(tmp_path, "ryo-rust", "projects/ryo/crates/languages/adapters/rust", [{"name": "ryo-language", "kind": None}]),
        _pkg(
            tmp_path,
            "ryo-engine",
            "projects/ryo/crates/engine",
            [{"name": "ryo-programs", "kind": None}, {"name": "ryo-language", "kind": None}],
        ),
        _pkg(tmp_path, "ryo-query", "projects/ryo/crates/workflows/query", [{"name": "ryo-engine", "kind": None}]),
        _pkg(tmp_path, "ryo-validate", "projects/ryo/crates/workflows/validate", [{"name": "ryo-plan", "kind": None}]),
        _pkg(tmp_path, "ryo-sdk", "projects/ryo/crates/edges/sdk", [{"name": "ryo-query", "kind": None}, {"name": "ryo-store", "kind": None}]),
        _pkg(
            tmp_path,
            "ryo-cli",
            "projects/ryo/crates/edges/cli",
            [
                {"name": "ryo-query", "kind": None},
                {"name": "ryo-validate", "kind": None},
                {"name": "ryo-python", "kind": None},
                {"name": "ryo-rust", "kind": None},
                {"name": "ryo-sdk", "kind": "dev"},
            ],
        ),
        _pkg(tmp_path, "ryo-replay", "tools/perf/runners/replay", [{"name": "ryo-table", "kind": "build"}]),
        _pkg(tmp_path, "ryo-distribution", "projects/ryo/distribution", testable=False),
    ]
    metadata = {
        "workspace_root": str(ws),
        "workspace_members": [pkg["id"] for pkg in packages],
        "packages": packages,
    }
    return affected.load_graph(metadata)


def test_single_leaf_crate_edit_selects_only_crate_and_rdeps_once(tmp_path: Path) -> None:
    graph = _ryo_like_graph(tmp_path)
    selection = affected.select_targets(graph, tmp_path, ["projects/ryo/crates/kernel/table/adapters/store/src/lib.rs"])
    assert selection.mode == "packages"
    assert selection.direct == ("ryo-store",)
    # Dev-dep edge from ryo-cli -> ryo-sdk propagates cleanly too.
    assert selection.packages == ("ryo-cli", "ryo-sdk", "ryo-store")
    cmd = affected.build_nextest_command(selection)
    assert cmd == [
        "cargo",
        "nextest",
        "run",
        "--locked",
        "--all-features",
        "--no-tests=pass",
        "-p",
        "ryo-cli",
        "-p",
        "ryo-sdk",
        "-p",
        "ryo-store",
    ]


def test_multi_crate_edit_deduplicates_and_skips_unrelated_language_adapters(tmp_path: Path) -> None:
    graph = _ryo_like_graph(tmp_path)
    selection = affected.select_targets(
        graph,
        tmp_path,
        [
            "projects/ryo/crates/kernel/operators/src/eval.rs",
            "projects/ryo/crates/engine/src/service.rs",
            "projects/ryo/crates/workflows/query/src/lib.rs",
        ],
    )
    assert selection.mode == "packages"
    assert selection.direct == ("ryo-engine", "ryo-operators", "ryo-query")
    assert selection.packages == (
        "ryo-cli",
        "ryo-engine",
        "ryo-operators",
        "ryo-plan",
        "ryo-programs",
        "ryo-query",
        "ryo-sdk",
        "ryo-validate",
    )
    assert "ryo-python" not in selection.packages
    assert "ryo-rust" not in selection.packages
    cmd = affected.build_nextest_command(selection, ("--no-fail-fast",))
    assert cmd is not None
    assert cmd.count("-p") == len(selection.packages)
    assert cmd[-1] == "--no-fail-fast"


def test_fixture_file_edit_inside_language_adapter_selects_adapter_and_rdeps(tmp_path: Path) -> None:
    graph = _ryo_like_graph(tmp_path)
    selection = affected.select_targets(
        graph,
        tmp_path,
        ["projects/ryo/crates/languages/adapters/python/tests/fixtures/suite/sample.py"],
    )
    assert selection.mode == "packages"
    assert selection.direct == ("ryo-python",)
    assert selection.packages == ("ryo-cli", "ryo-python")


def test_workspace_manifest_lockfile_nextest_config_and_unmatched_files_fail_closed_to_workspace(tmp_path: Path) -> None:
    graph = _ryo_like_graph(tmp_path)
    for trigger in (
        "projects/ryo/Cargo.toml",
        "projects/ryo/Cargo.lock",
        "projects/ryo/.config/nextest.toml",
        "projects/ryo/.cargo/config.toml",
        "projects/ryo/asymptote.toml",
        "projects/ryo/fixtures/shared.json",
        "projects/ryo/examples/python/api/main.py",
        "projects/ryo/clippy.toml",
        "rust-toolchain.toml",
        ".cargo/config.toml",
        "tools/install.py",
        ".github/workflows/check.yml",
        "ci/scripts/checks/affected_nextest.py",
        "ci/scripts/checks/cargo_diagnostics.py",
    ):
        selection = affected.select_targets(graph, tmp_path, [trigger])
        assert selection.mode == "workspace", trigger
        assert affected.build_nextest_command(selection) == [
            "cargo",
            "nextest",
            "run",
            "--workspace",
            "--locked",
            "--all-features",
            "--no-tests=fail",
        ]


def test_repo_workspace_triggers_are_covered_by_changes_shared_fanout() -> None:
    for path in affected.REPO_WORKSPACE_TRIGGERS:
        assert is_shared_change(path), path
    for prefix in affected.REPO_WORKSPACE_TRIGGER_PREFIXES:
        assert is_shared_change(f"{prefix}example.py"), prefix


def test_docs_only_asymptote_locks_and_unrelated_edits_skip_nextest_cleanly(tmp_path: Path) -> None:
    graph = _ryo_like_graph(tmp_path)
    for ignored in (
        ["projects/ryo/README.md"],
        ["projects/ryo/docs/architecture.md"],
        ["projects/ryo/LICENSE", "projects/ryo/CHANGELOG.md"],
        ["projects/ryo/.asymptote/operations/03c3896695a8e27bc0de857557b2c84ae7217c3232d53672564406822d1c5b48.lock"],
        ["tools/perf/e2e-gate/runner/src/gate.rs"],
        ["projects/tastemaker/cli/src/main.rs"],
    ):
        selection = affected.select_targets(graph, tmp_path, ignored)
        assert selection.mode == "skip", ignored
        assert affected.build_nextest_command(selection) is None


def test_package_with_zero_test_functions_uses_no_tests_pass_in_packages_mode(tmp_path: Path) -> None:
    ws = tmp_path / "projects/demo"
    packages = [_pkg(tmp_path, "types-only", "projects/demo/crates/types-only", testable=True)]
    graph = affected.load_graph({"workspace_root": str(ws), "workspace_members": [p["id"] for p in packages], "packages": packages})
    selection = affected.select_targets(graph, tmp_path, ["projects/demo/crates/types-only/src/lib.rs"])
    assert selection.mode == "packages"
    assert selection.packages == ("types-only",)
    cmd = affected.build_nextest_command(selection)
    assert cmd is not None
    assert "--no-tests=pass" in cmd
    assert "--no-tests=fail" not in cmd


def test_transitive_non_member_local_path_dependency_is_tracked_via_resolve(tmp_path: Path) -> None:
    ws = tmp_path / "projects/demo"
    inst = _pkg(tmp_path, "inst-iface", "tools/perf/instrumentation/interface")
    inst["source"] = None
    helper = _pkg(
        tmp_path,
        "local-replay",
        "tools/perf/runners/replay",
        [{"name": "inst-iface", "kind": None, "path": str(tmp_path / "tools/perf/instrumentation/interface")}],
    )
    helper["source"] = None
    member_a = _pkg(
        tmp_path,
        "demo-core",
        "projects/demo/crates/core",
        [{"name": "local-replay", "kind": None, "path": str(tmp_path / "tools/perf/runners/replay")}],
    )
    member_a["source"] = None
    member_b = _pkg(tmp_path, "demo-cli", "projects/demo/crates/cli", [{"name": "demo-core", "kind": None}])
    member_b["source"] = None
    registry_pkg = {
        "id": "registry+https://github.com/rust-lang/crates.io-index#serde@1.0.0",
        "name": "serde",
        "source": "registry+https://github.com/rust-lang/crates.io-index",
        "manifest_path": "/cargo/registry/serde/Cargo.toml",
        "dependencies": [],
        "targets": [{"name": "serde", "kind": ["lib"], "test": True}],
    }
    metadata = {
        "workspace_root": str(ws),
        "workspace_members": [member_a["id"], member_b["id"]],
        "packages": [inst, helper, member_a, member_b, registry_pkg],
        "resolve": {
            "nodes": [
                {"id": inst["id"], "dependencies": [registry_pkg["id"]]},
                {"id": helper["id"], "dependencies": [inst["id"]]},
                {"id": member_a["id"], "dependencies": [helper["id"]]},
                {"id": member_b["id"], "dependencies": [member_a["id"]]},
                {"id": registry_pkg["id"], "dependencies": []},
            ]
        },
    }
    graph = affected.load_graph(metadata)
    selection = affected.select_targets(graph, tmp_path, ["tools/perf/instrumentation/interface/src/lib.rs"])
    assert selection.mode == "packages"
    assert selection.direct == ("demo-core",)
    assert selection.packages == ("demo-cli", "demo-core")


def test_non_testable_distribution_package_only_edit_skips_instead_of_failing_no_tests(tmp_path: Path) -> None:
    graph = _ryo_like_graph(tmp_path)
    selection = affected.select_targets(graph, tmp_path, ["projects/ryo/distribution/npm/test.rs"])
    assert selection.mode == "skip"
    assert selection.direct == ("ryo-distribution",)
    assert "no runnable nextest targets" in selection.reason


def test_external_path_dep_and_out_of_tree_workspace_member_map_accurately(tmp_path: Path) -> None:
    graph = _ryo_like_graph(tmp_path)
    ext = affected.select_targets(graph, tmp_path, ["tools/perf/instrumentation/interface/src/lib.rs"])
    assert ext.mode == "packages"
    assert ext.direct == ("ryo-operators",)
    assert "ryo-engine" in ext.packages and "ryo-cli" in ext.packages

    out_of_tree = affected.select_targets(graph, tmp_path, ["tools/perf/runners/replay/src/lib.rs"])
    assert out_of_tree.mode == "packages"
    assert out_of_tree.direct == ("ryo-replay",)
    assert out_of_tree.packages == ("ryo-replay",)


def test_longest_prefix_match_prefers_nested_crate(tmp_path: Path) -> None:
    ws = tmp_path / "projects/demo"
    packages = [
        _pkg(tmp_path, "outer", "projects/demo/crates/outer"),
        _pkg(tmp_path, "inner", "projects/demo/crates/outer/inner"),
    ]
    graph = affected.load_graph({"workspace_root": str(ws), "workspace_members": [p["id"] for p in packages], "packages": packages})
    selection = affected.select_targets(graph, tmp_path, ["projects/demo/crates/outer/inner/src/lib.rs"])
    assert selection.mode == "packages"
    assert selection.packages == ("inner",)


def test_base_ref_resolution_handles_stacked_prs_ci_pushes_and_local_runs() -> None:
    refs = {"origin/main", "origin/claude/wave-a", "main"}
    exists = refs.__contains__

    # Stacked PR in GitHub Actions: GITHUB_BASE_REF resolves to origin/<base>.
    assert affected.resolve_base_ref(None, {"GITHUB_ACTIONS": "true", "GITHUB_BASE_REF": "claude/wave-a"}, exists) == "origin/claude/wave-a"
    # Standard PR targeting main.
    assert affected.resolve_base_ref(None, {"GITHUB_ACTIONS": "true", "GITHUB_BASE_REF": "main"}, exists) == "origin/main"
    # Push to main / workflow_dispatch in CI: no GITHUB_BASE_REF -> None (--workspace fallback).
    assert affected.resolve_base_ref(None, {"GITHUB_ACTIONS": "true", "GITHUB_BASE_REF": ""}, exists) is None
    # Explicit --base overrides GITHUB_BASE_REF.
    assert affected.resolve_base_ref("claude/wave-a", {"GITHUB_BASE_REF": "main"}, exists) == "origin/claude/wave-a"
    assert affected.resolve_base_ref("origin/main", {"GITHUB_BASE_REF": "claude/wave-a"}, exists) == "origin/main"
    # Local dev without CI env defaults to origin/main, or main if no origin.
    assert affected.resolve_base_ref(None, {}, exists) == "origin/main"
    assert affected.resolve_base_ref(None, {}, lambda r: r == "main") == "main"


def test_dry_run_against_real_ryo_workspace_wave_b1_skips_language_adapters(monkeypatch) -> None:
    monkeypatch.setenv("RUSTC_WRAPPER", "")  # Only resolve metadata, as in the root job.
    script = Path(__file__).with_name("affected_nextest.py")
    done = subprocess.run(
        [
            sys.executable,
            str(script),
            "--dry-run",
            "--files",
            "projects/ryo/crates/kernel/plan/src/lib.rs",
            "projects/ryo/crates/kernel/programs/src/lib.rs",
            "projects/ryo/crates/engine/src/lib.rs",
            "projects/ryo/crates/workflows/query/src/lib.rs",
        ],
        cwd=REPO_ROOT / "projects/ryo",
        capture_output=True,
        text=True,
        check=False,
    )
    assert done.returncode == 0, done.stderr
    assert "idiomatic-sh-ryo-plan" in done.stdout
    assert "idiomatic-sh-ryo-engine" in done.stdout
    assert "idiomatic-sh-ryo-query" in done.stdout
    assert "idiomatic-sh-ryo-python" not in done.stdout
    assert "idiomatic-sh-ryo-rust" not in done.stdout
    assert "idiomatic-sh-ryo-typescript" not in done.stdout


def test_real_git_branch_and_uncommitted_edit_detected_by_dry_run(tmp_path: Path) -> None:
    """Verify git merge-base diff catches both committed branch edits and local working-tree edits."""
    env = {
        "GIT_AUTHOR_NAME": "test",
        "GIT_AUTHOR_EMAIL": "test@example.com",
        "GIT_COMMITTER_NAME": "test",
        "GIT_COMMITTER_EMAIL": "test@example.com",
        "PATH": subprocess.os.environ.get("PATH", ""),
    }

    def git(*args: str) -> None:
        subprocess.run(["git", *args], cwd=tmp_path, env=env, check=True, capture_output=True, text=True)

    git("init", "-b", "main")
    (tmp_path / "README.md").write_text("base\n", encoding="utf-8")
    (tmp_path / "crates/a/src").mkdir(parents=True)
    (tmp_path / "crates/a/src/lib.rs").write_text("pub fn a() {}\n", encoding="utf-8")
    git("add", ".")
    git("commit", "-m", "init")

    git("checkout", "-b", "feature")
    (tmp_path / "README.md").write_text("branch edit\n", encoding="utf-8")
    git("add", "README.md")
    git("commit", "-m", "docs")
    # Uncommitted edit in crate a.
    (tmp_path / "crates/a/src/lib.rs").write_text("pub fn a() { let _ = 1; }\n", encoding="utf-8")

    changed = affected._git_changed_paths(tmp_path, "main")
    assert changed == ["README.md", "crates/a/src/lib.rs"]


def test_junit_flag_emits_valid_empty_xml_on_skip_and_routes_logs_to_stderr(monkeypatch) -> None:
    import xml.etree.ElementTree as ET

    monkeypatch.setenv("RUSTC_WRAPPER", "")  # Only resolve metadata, as in the root job.
    script = Path(__file__).with_name("affected_nextest.py")
    done = subprocess.run(
        [sys.executable, str(script), "--junit", "--files", "projects/ryo/README.md"],
        cwd=REPO_ROOT / "projects/ryo",
        capture_output=True,
        text=True,
        check=False,
    )
    assert done.returncode == 0, done.stderr
    assert "skipping nextest" in done.stderr
    assert "skipping nextest" not in done.stdout
    root = ET.fromstring(done.stdout)
    assert root.tag == "testsuites"
    assert root.attrib.get("failures") == "0"
    assert root.attrib.get("errors") == "0"


def test_junit_flag_executes_run_nextest_and_forwards_exit_code(monkeypatch, capsys) -> None:
    captured: dict[str, object] = {}

    def fake_run_nextest(args, *, cwd=None):
        captured["args"] = list(args)
        captured["cwd"] = cwd
        print('<?xml version="1.0" encoding="UTF-8"?><testsuites tests="1" failures="1" errors="0"/>')
        return 100

    monkeypatch.setattr(affected, "run_nextest", fake_run_nextest)
    code = affected.main(["--all", "--junit"], cwd=REPO_ROOT / "projects/asymptote")
    out = capsys.readouterr()
    assert code == 100
    assert captured["args"] == ["--workspace", "--locked", "--all-features", "--no-tests=fail"]
    assert "running --workspace" in out.err
    assert "running --workspace" not in out.out
    assert "<testsuites" in out.out
