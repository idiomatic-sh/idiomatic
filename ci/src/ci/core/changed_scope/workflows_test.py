"""Verify triggers, setup, job dependencies and portable CLI invocations."""

from __future__ import annotations

import json
import re
import shutil
import subprocess
from pathlib import Path

import pytest
import tomllib
import yaml

from ci.cli.changed_scope import composition as changes_composition
from ci.cli.changed_scope import composition as groups_composition
from ci.core.changed_scope.domain.changes.service import (
    DECIDED as OPERATIONS,
)
from ci.core.changed_scope.domain.changes.service import (
    PERF_PRODUCTS,
    ROOT_ONLY,
    ROOT_ONLY_CI_FILES,
    ROOT_ONLY_CI_PREFIXES,
    ROOT_ONLY_DIRS,
    SHARED,
)
from ci.core.changed_scope.domain.changes.types import CrateTarget as ChangesCrateTarget
from ci.core.changed_scope.domain.changes.types import Plan as ChangesPlan
from ci.core.changed_scope.domain.changes.types import Request as ChangesRequest
from ci.core.changed_scope.outbound.builds.adapters.file import (
    factory as builds_factory,
)
from ci.core.changed_scope.outbound.manifest.adapters.file import (
    factory as manifest_factory,
)
from ci.core.changed_scope.outbound.suites.adapters.file import (
    factory as suites_factory,
)
from ci.kernel.products.domain.types import PRODUCTS
from ci.kernel.suites.adapters.asymptote.adapter import selector
from ci.kernel.suites.types import Suite
from tools import install

ROOT = Path(__file__).resolve().parents[5]
DIRECTORY = ROOT / ".github/workflows"
WORKFLOWS = sorted(DIRECTORY.glob("*.yml"))

SCOPE_COMMANDS = {
    "test-bdd": "acceptance_test scenarios",
    "test-default": "unit_test defaults",
    "coverage": "coverage measurement",
    "hack": "lint_code targets features",
    "check-all-targets": "lint_code targets all",
}
SUITE_FEATURES = {
    "pull-request": "lint_code",
    "root": "lint_architecture",
    "check-lint": "lint_architecture",
    "check-architecture": "lint_architecture",
    "check-cross-os": "acceptance_test",
    "check-coverage": "coverage",
    "check-gates": "lint_code",
    "check-tests": "unit_test",
    "check-msrv": "lint_code",
    "crate": "unit_test",
    "check-perf": "performance",
    "check": '"$FEATURE"',
}
NIGHTLY_INSTALL = 'uv run --script tools/install.py --profile "$PROFILE" --no-build'
NIGHTLY_CHECK = 'uv run --project ci --locked ci "$FEATURE" suite --hosted --root "$ROOT" "$SELECTOR"'

# The one command a job's checks are, with optional format, timings, root, groups (plain or quoted), and --diff <rev>.
CHECK = re.compile(
    r'uv run --project ci --locked ci [a-z_]+ suite( --hosted)?( --timings)?( --root (?:[\w./-]+|"[\w./$-]+"))?( --groups (?:[a-z][a-z-]*(?:,[a-z][a-z-]*)*(?:value)?|"[\w./$-]+"))?( --diff [\w./-]+)?'
)
# A job that does not check runs one hexagonal job command (`ci <feature> <operation>`) with plain arguments (or only actions).
COMMAND = re.compile(
    r'(?:uv run --project ci --locked ci|python3 -m ci\.cli) (?:changed_scope (?:changes|suites)|release (?:tag|dispatch|publish))( (?:\'?[\w./=-]+\'?|--[a-z-]+="\$[A-Z_]+"))*'
)
HANDED = {"PYTHONPATH", "BASE_REF", "CARGO_REGISTRY_TOKEN", "COMMIT", "GH_TOKEN", "INPUT_PRODUCT", "PRODUCT"}
# Allowed triggers per workflow.
ALLOWED = {"workflow_dispatch", "pull_request"}
REQUESTED = {"check.yml"}
PULL_REQUEST = {"types": ["opened", "synchronize", "reopened", "ready_for_review"]}
READY = "github.event_name != 'pull_request' || !github.event.pull_request.draft"
SCHEDULED = {"nightly.yml"}
UPLOAD = "actions/upload-artifact@"
SETUP = re.compile(r"^(rustup toolchain install|uv run --script tools/install\.py( --profile [a-z-]+)?( --no-build)?)$")

# Check workflow constants.
CHANGES = "changes"
CHANGES_RUN = 'python3 -m ci.cli changed_scope changes --event=${{ github.event_name }} --base="$BASE_REF"'
CHANGES_ENV = {"PYTHONPATH": "ci/src", "BASE_REF": "${{ github.base_ref }}"}
CHANGES_OUTPUTS = {
    name: "${{ steps.changes.outputs." + name + " }}"
    for name in (
        "products",
        "lint_products",
        "architecture_products",
        "workspaces",
        "msrv",
        "release_tests",
        "crates",
        "cross_os",
        "coverage",
        "perf_products",
        "skips",
    )
}
PRODUCTS_MATRIX = "${{ fromJSON(needs.changes.outputs.architecture_products) }}"
WORKSPACES_MATRIX = "${{ fromJSON(needs.changes.outputs.workspaces) }}"
PERF_PRODUCTS_MATRIX = "${{ fromJSON(needs.changes.outputs.perf_products) }}"
DECIDED = changes_composition.matrix().jobs(OPERATIONS)
GATED = [CHANGES, "pull-request", "root", *DECIDED]


def decided(name: str) -> str:
    """The condition of a job `changes` decides: skips drafts and skips when `changes` outputs it in `skips`."""
    return f"({READY}) && !contains(fromJSON(needs.changes.outputs.skips), '{name}')"


CONDITIONS = {CHANGES: READY, "pull-request": READY} | {name: decided(name) for name in DECIDED}
VERDICT = "gate"
GATE_CONDITION = "always()"
ALLOWED_SKIPS = "${{ needs.changes.outputs.skips }}"


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def triggers(workflow: dict) -> set[str]:
    """What starts the workflow. YAML 1.1, which PyYAML reads, takes the key `on` for true."""
    return set(workflow["on" if "on" in workflow else True])


def environment(job: dict) -> str | None:
    """The environment a job runs in, named alone or as `name:`."""
    named = job.get("environment")
    return named.get("name") if isinstance(named, dict) else named


def trigger_problems(name: str, workflow: dict) -> list[str]:
    """What starts the workflow that may not."""
    started = triggers(workflow)
    allowed = ALLOWED | ({"schedule"} if name in SCHEDULED else set())
    found = [f"{name} starts on {each}" for each in sorted(started - allowed)]
    on = workflow["on" if "on" in workflow else True]
    if "pull_request" in started and name not in REQUESTED:
        found.append(f"{name} starts on pull_request")
    elif "pull_request" in started:
        given = (on.get("pull_request") if isinstance(on, dict) else None) or {}
        if "branches" in given:
            found.append(f"{name} filters pull requests by branch, which skips stacked pull requests")
        elif given != PULL_REQUEST:
            found.append(
                f"{name} must start on {PULL_REQUEST['types']} of a pull request, a draft turning ready among them"
            )
    jobs = workflow["jobs"]
    if ("publish" in jobs or any(environment(job) == "release" for job in jobs.values())) and started - {
        "workflow_dispatch"
    }:
        found.append(f"{name} publishes, so it starts only by hand")
    return found


def checks(job: dict) -> list[int]:
    """The positions of the job's steps that call `CI suite`."""
    return [
        index
        for index, step in enumerate(job["steps"])
        if re.search(r'^uv run --project ci --locked ci (?:[a-z_]+|"\$FEATURE") suite\b', step.get("run", ""))
    ]


def needs(job: dict) -> list[str]:
    """The jobs this job waits for."""
    waits = job.get("needs", [])
    return [waits] if isinstance(waits, str) else list(waits)


def problems(workflow: dict, *, release: bool = False) -> list[str]:
    """What keeps the workflow from being a thin edge over `CI suite` and hexagonal `ci/` commands."""
    jobs = workflow["jobs"]
    found = []
    for name, job in jobs.items():
        positions = checks(job)
        if len(positions) > 1:
            found.append(f"{name} calls CI suite {len(positions)} times")
        elif positions:
            for pos in positions:
                run = re.sub(r"\$\{\{.*?\}\}", "value", job["steps"][pos]["run"].strip())
                if run != NIGHTLY_CHECK and not CHECK.fullmatch(run):
                    found.append(
                        f"{name} runs {run!r}, not one `CI suite [--root <dir>] [--groups <groups>] [--diff <rev>]`"
                    )
            following = job["steps"][positions[-1] + 1 :]
            if any(not step.get("uses", "").startswith(UPLOAD) for step in following):
                found.append(f"{name} does not end in its CI suite step")
        else:
            steps = [step for step in job["steps"] if "run" in step]
            runs = [re.sub(r"\$\{\{.*?\}\}", "value", step["run"].strip()) for step in steps]
            runs = [each for each in runs if not SETUP.fullmatch(each)]
            if len(runs) > 1 or any(not COMMAND.fullmatch(each) for each in runs):
                found.append(f"{name} does not check and does not run exactly one job command: {runs}")
            if any(set(step.get("env", {})) - HANDED for step in job["steps"]):
                found.append(f"{name} hands a step more than {sorted(HANDED)}")

    def gated(name: str, seen: frozenset[str] = frozenset()) -> bool:
        return bool(checks(jobs[name])) or any(
            gated(each, seen | {name}) for each in needs(jobs[name]) if each not in seen
        )

    deciding = {each for name in jobs if gated(name) for each in needs(jobs[name])}
    if release:
        if any(checks(job) for job in jobs.values()):
            found.append("release must not repeat checks")
        if set(jobs) != {"tag", "dispatch", "build", "publish"}:
            found.append("release must only coordinate, build and publish")
        return found
    found += [
        f"{name} neither checks nor waits for a job that does"
        for name in jobs
        if not gated(name) and name not in deciding
    ]
    if not any(checks(job) for job in jobs.values()):
        found.append("no job calls CI suite")
    return found


def job(*run: str, needs: str | None = None) -> dict:
    return {"steps": [{"run": each} for each in run]} | ({"needs": needs} if needs else {})


@pytest.mark.parametrize("path", WORKFLOWS, ids=lambda path: path.name)
def test_every_workflow_runs_only_on_its_allowed_triggers(path: Path) -> None:
    """Required by idiomatic.arch/ci: every workflow runs only on its allowed triggers."""
    assert trigger_problems(path.name, yaml.safe_load(read(path))) == []


@pytest.mark.parametrize("path", WORKFLOWS, ids=lambda path: path.name)
def test_every_workflow_uses_one_feature_command(path: Path) -> None:
    """Required by idiomatic.arch/ci: every checking job ends in one `CI suite` call and every non-checking job runs one hexagonal `ci/` command."""
    assert problems(yaml.safe_load(read(path)), release=path.name == "release.yml") == []


def test_only_check_nightly_and_release_workflows_exist() -> None:
    assert {path.name for path in DIRECTORY.iterdir()} == {"check.yml", "nightly.yml", "release.yml"}


def test_sccache_gha_setup() -> None:
    action = "actions/github-script@3a2844b7e9c422d3c10d287c895573f7108da1b3"
    for path in WORKFLOWS:
        for name, job in yaml.safe_load(read(path))["jobs"].items():
            steps = job["steps"]
            setup = [i for i, step in enumerate(steps) if step.get("uses", "").startswith("actions/github-script@")]
            compiling = any("rustup toolchain install" == step.get("run") for step in steps)
            if path.name in {"check.yml", "nightly.yml"} and compiling:
                (index,) = setup
                assert steps[index] == {
                    "uses": action,
                    "with": {"script": "require('./.github/scripts/sccache-gha.js')"},
                }
                assert any("tools/install.py" in step.get("run", "") for step in steps[:index])
                assert index < checks(job)[0]
            else:
                assert not setup, (path, name)


CACHE_V1 = {"ACTIONS_CACHE_URL": "https://cache.example/"}
CACHE_V2 = {"ACTIONS_RESULTS_URL": "https://results.example/", "ACTIONS_CACHE_SERVICE_V2": "True"}


def run_cache_action(env):
    node = shutil.which("node")
    assert node
    script = DIRECTORY.parent / "scripts/sccache-gha.js"
    return subprocess.run([node, script], check=False, env=env, capture_output=True, text=True)


@pytest.mark.parametrize(
    ("settings", "expected"),
    [
        (CACHE_V2, CACHE_V2),
        (CACHE_V2 | {"ACTIONS_CACHE_SERVICE_V2": "1"}, CACHE_V2 | {"ACTIONS_CACHE_SERVICE_V2": "1"}),
        (CACHE_V2 | {"ACTIONS_CACHE_URL": ""}, CACHE_V2),
        (CACHE_V2 | CACHE_V1, CACHE_V2 | CACHE_V1),
        (CACHE_V1, CACHE_V1),
        (CACHE_V1 | CACHE_V2 | {"ACTIONS_CACHE_SERVICE_V2": "false"}, CACHE_V1),
        (CACHE_V1 | CACHE_V2 | {"ACTIONS_RESULTS_URL": ""}, CACHE_V1),
    ],
)
def test_sccache_action_exports_only_masked_cache_settings(tmp_path, settings, expected) -> None:
    output = tmp_path / "env"
    output.write_text("EXISTING=value\n")
    env = {**settings, "ACTIONS_RUNTIME_TOKEN": "test%token", "GITHUB_ENV": str(output), "UNRELATED": "private"}
    result = run_cache_action(env)
    assert result.returncode == 0 and result.stderr == ""
    assert result.stdout == "::add-mask::test%25token\n"
    exports = {**expected, "ACTIONS_RUNTIME_TOKEN": "test%token", "SCCACHE_GHA_ENABLED": "true"}
    first, *lines = read(output).splitlines()
    assert first == "EXISTING=value"
    assert sorted(lines) == sorted(f"{key}={value}" for key, value in exports.items())


@pytest.mark.parametrize(
    "settings",
    [
        {},
        {"ACTIONS_CACHE_URL": "", "ACTIONS_RESULTS_URL": "", "ACTIONS_CACHE_SERVICE_V2": "true"},
        {"ACTIONS_RESULTS_URL": "https://results.example/"},
        CACHE_V2 | {"ACTIONS_CACHE_SERVICE_V2": "false"},
        CACHE_V2 | {"ACTIONS_RUNTIME_TOKEN": None},
        CACHE_V1 | {"ACTIONS_RUNTIME_TOKEN": ""},
        CACHE_V1 | {"GITHUB_ENV": None},
        CACHE_V2 | {"GITHUB_ENV": ""},
    ],
)
def test_sccache_action_skips_incomplete_settings(tmp_path, settings) -> None:
    output = tmp_path / "env"
    env = {"ACTIONS_RUNTIME_TOKEN": "secret", "GITHUB_ENV": str(output), **settings}
    result = run_cache_action({key: value for key, value in env.items() if value is not None})
    assert result.returncode == 0 and result.stdout == result.stderr == ""
    assert not output.exists()


@pytest.mark.parametrize("name", [*CACHE_V1, *CACHE_V2, "ACTIONS_RUNTIME_TOKEN", "GITHUB_ENV"])
@pytest.mark.parametrize("newline", ["\r", "\n"])
def test_sccache_action_rejects_newlines_without_leaking_credentials(tmp_path, name, newline) -> None:
    output = tmp_path / "env"
    env = {**CACHE_V1, **CACHE_V2, "ACTIONS_RUNTIME_TOKEN": "secret", "GITHUB_ENV": str(output)}
    env["ACTIONS_CACHE_SERVICE_V2"] = "false"
    env[name] += newline + "INJECTED=value"
    result = run_cache_action(env)
    assert result.returncode != 0 and result.stdout == ""
    assert f"Error: Invalid {name}" in result.stderr.splitlines()
    assert "secret" not in result.stderr and "INJECTED" not in result.stderr
    assert not output.exists()


def test_every_cargo_step_has_sccache_or_disables_the_wrapper() -> None:
    assert tomllib.loads(read(ROOT / ".cargo/config.toml"))["build"]["rustc-wrapper"] == "sccache"
    for path in WORKFLOWS:
        workflow = yaml.safe_load(read(path))
        for name, job in workflow["jobs"].items():
            installed = False
            for step in job["steps"]:
                command = step.get("run", "")
                action = step.get("uses", "")
                if command == NIGHTLY_INSTALL:
                    assert path.name == "nightly.yml" and step["env"]["PROFILE"] == "${{ matrix.profile }}"
                    profiles = {row["profile"] for row in groups_composition.build_suites().suite_rows()} | {
                        "model-check",
                        "fuzz",
                    }
                    assert "if" not in step and not step.get("continue-on-error")
                    for profile in profiles:
                        archives = install.PROFILES[profile].archives
                        assert archives is None or "sccache" in archives
                    installed = True
                    continue
                if SETUP.fullmatch(command) and "tools/install.py" in command:
                    args = install.parse(command.split()[4:])
                    profile = install.PROFILES[args.profile]
                    if "if" not in step and not step.get("continue-on-error"):
                        installed |= profile.archives is None or "sccache" in profile.archives
                    continue

                # The repository tests query Cargo metadata. Only the PR title check is independent of Cargo.
                check = " suite --hosted" in command and not command.endswith(" --groups pull-request")
                cargo = re.search(r"\b(?:cargo|cross|maturin)\s|ci release publish", command)
                if not (check or cargo or action.startswith(("Swatinem/rust-cache@", "PyO3/maturin-action@"))):
                    continue
                env = workflow.get("env", {}) | job.get("env", {}) | step.get("env", {})
                wrapper = env.get("RUSTC_WRAPPER", "sccache")
                context = (path.name, name, command or action)
                assert wrapper == ("sccache" if installed else ""), context
                if action.startswith("Swatinem/rust-cache@"):
                    assert not installed and step["env"]["RUSTC_WRAPPER"] == "", context
                if name == "root" or path.name == "release.yml":
                    assert env["CARGO_BUILD_RUSTC_WRAPPER"] == "", context


def test_no_workflow_or_pr_asymptote_tool_invokes_cargo_install_or_cargo_run_manifest_path() -> None:
    """Permanent zero-build-to-install guard: neither CI workflows nor PR asymptote.toml tools may invoke `cargo install` or `cargo run --manifest-path`."""
    forbidden = re.compile(r"\bcargo\s+install\b|\bcargo\s+run\b[^\n]*--manifest-path")
    for path in WORKFLOWS:
        text = read(path)
        assert not forbidden.search(text), f"{path.name} invokes forbidden build-to-install command"
        workflow = yaml.safe_load(text)
        for name, defined in workflow["jobs"].items():
            for step in defined.get("steps", []):
                cmd = str(step.get("run", ""))
                if "tools/install.py" in cmd:
                    assert "--no-build" in cmd, f"{path.name}:{name} runs tools/install.py without --no-build"
    for manifest in [ROOT / "asymptote.toml", *sorted(ROOT.glob("projects/*/asymptote.toml"))]:
        for tool in tomllib.loads(read(manifest))["tools"]:
            if "pr" in tool["groups"] or "lint" in tool["groups"] or "repository" in tool["groups"]:
                joined = " ".join(tool["run"])
                assert not forbidden.search(joined), (
                    f"{manifest}:{tool['id']} invokes forbidden build-to-install command: {joined}"
                )


def test_no_workflow_caches_asymptote_cache_or_keys_cargo_bin_on_project_cargo_toml() -> None:
    """Asymptote 0.2.0 removes `.asymptote/cache` reuse, and `cargo-bin` keys must not bust across product Cargo.toml edits."""
    for path in WORKFLOWS:
        text = read(path)
        assert ".asymptote/cache" not in text, f"{path.name} still references retired .asymptote/cache"
        workflow = yaml.safe_load(text)
        for name, defined in workflow["jobs"].items():
            for step in defined.get("steps", []):
                if step.get("uses", "").startswith(("actions/cache@", "actions/cache/restore@", "actions/cache/save@")):
                    key = str(step.get("with", {}).get("key", ""))
                    if "cargo-bin" in key:
                        assert "projects/*/Cargo.toml" not in key, (
                            f"{path.name}:{name} hashes projects/*/Cargo.toml in cargo-bin cache key"
                        )


def test_a_job_that_installs_and_ends_in_one_check_is_a_thin_edge() -> None:
    assert (
        problems(
            {
                "jobs": {
                    "check": job(
                        "uv run --script tools/install.py --profile pr-rust --no-build",
                        "uv run --project ci --locked ci lint_architecture suite --groups pr --diff origin/main",
                    )
                }
            }
        )
        == []
    )


def test_a_job_that_installs_with_the_script_and_ends_in_one_check_is_a_thin_edge() -> None:
    assert (
        problems(
            {
                "jobs": {
                    "check": job(
                        "uv run --script tools/install.py --profile full --no-build",
                        "uv run --project ci --locked ci lint_architecture suite --groups check",
                    )
                }
            }
        )
        == []
    )


def test_a_job_that_waits_for_the_checking_job_is_gated_by_it() -> None:
    publish = job(
        "rustup toolchain install",
        "uv run --script tools/install.py --profile full --no-build",
        "uv run --project ci --locked ci release publish --publish",
        needs="check",
    )
    assert (
        problems(
            {"jobs": {"check": job("uv run --project ci --locked ci lint_architecture suite"), "publish": publish}}
        )
        == []
    )


def test_a_job_that_runs_more_than_its_job_command_is_refused() -> None:
    workflow = {
        "jobs": {
            "check": job("uv run --project ci --locked ci lint_architecture suite"),
            "publish": job("echo", "uv run --project ci --locked ci release publish", needs="check"),
        }
    }
    assert len(problems(workflow)) == 1 and "exactly one job command" in problems(workflow)[0]
    chained = {
        "jobs": {
            "check": job("uv run --project ci --locked ci lint_architecture suite"),
            "publish": job("uv run --project ci --locked ci release publish && echo", needs="check"),
        }
    }
    assert len(problems(chained)) == 1


def test_a_step_handed_more_than_the_tokens_is_refused() -> None:
    extra_env = job("uv run --project ci --locked ci release publish", needs="check")
    extra_env["steps"][0]["env"] = {"CARGO_REGISTRY_TOKEN": "x", "OTHER": "y"}
    assert problems(
        {"jobs": {"check": job("uv run --project ci --locked ci lint_architecture suite"), "publish": extra_env}}
    ) == [f"publish hands a step more than {sorted(HANDED)}"]


def test_a_job_that_does_not_end_in_its_check_is_refused() -> None:
    assert problems(
        {"jobs": {"check": job("uv run --project ci --locked ci lint_architecture suite", "echo done")}}
    ) == ["check does not end in its CI suite step"]


def test_a_check_may_take_its_group_from_the_matrix_and_upload_what_its_tools_left() -> None:
    expression = "$" + "{" * 2 + " matrix.group " + "}" * 2
    checking = job(
        "uv run --script tools/install.py --profile full --no-build",
        f"uv run --project ci --locked ci lint_architecture suite --groups {expression}",
    )
    checking["steps"].append(
        {"uses": "actions/upload-artifact@0000000000000000000000000000000000000000", "with": {"path": "target"}}
    )
    assert problems({"jobs": {"check": checking}}) == []


def test_a_job_that_checks_twice_is_refused() -> None:
    assert problems(
        {
            "jobs": {
                "check": job(
                    "uv run --project ci --locked ci lint_architecture suite --groups lint",
                    "uv run --project ci --locked ci lint_architecture suite --groups test",
                )
            }
        }
    ) == ["check calls CI suite 2 times"]


def test_a_check_that_chains_another_command_is_refused() -> None:
    assert (
        "not one `CI suite"
        in problems({"jobs": {"check": job("uv run --project ci --locked ci lint_architecture suite && echo done")}})[0]
    )


def test_a_job_that_neither_checks_nor_waits_for_a_check_is_refused() -> None:
    assert problems(
        {
            "jobs": {
                "check": job("uv run --project ci --locked ci lint_architecture suite"),
                "publish": job("uv run --project ci --locked ci release publish --publish"),
            }
        }
    ) == ["publish neither checks nor waits for a job that does"]


def test_a_workflow_that_never_calls_asymptote_is_refused() -> None:
    assert "no job calls CI suite" in problems(
        {"jobs": {"build": job("uv run --project ci --locked ci release publish")}}
    )


def test_a_job_that_decides_what_a_gated_job_runs_is_gated_by_it() -> None:
    tagging = {
        "jobs": {
            "tag": job("uv run --project ci --locked ci release tag --push"),
            "check": job("uv run --project ci --locked ci lint_architecture suite"),
            "build": job(needs="check"),
        }
    }
    tagging["jobs"]["build"]["needs"] = ["tag", "check"]
    assert problems(tagging) == []


def test_a_trigger_other_than_dispatch_is_told_apart() -> None:
    pushed = yaml.safe_load("on:\n  push:\n  workflow_dispatch:\njobs: {}\n")
    dispatched = yaml.safe_load("on:\n  workflow_dispatch:\njobs: {}\n")
    assert triggers(pushed) != {"workflow_dispatch"}
    assert triggers(dispatched) == {"workflow_dispatch"}


def test_a_schedule_starts_only_the_scheduled_workflows() -> None:
    scheduled = yaml.safe_load("on:\n  schedule:\n    - cron: '0 3 * * *'\n  workflow_dispatch:\njobs: {}\n")
    assert trigger_problems("check.yml", scheduled) == ["check.yml starts on schedule"]
    assert trigger_problems("nightly.yml", scheduled) == []
    assert trigger_problems("release.yml", scheduled) == ["release.yml starts on schedule"]


def test_a_pull_request_target_is_refused() -> None:
    assert trigger_problems("check.yml", yaml.safe_load("on:\n  pull_request_target:\njobs: {}\n")) == [
        "check.yml starts on pull_request_target"
    ]


def test_a_pull_request_trigger_allows_stacked_prs_and_refuses_branch_filters() -> None:
    stacked_ok = {"on": {"pull_request": PULL_REQUEST}, "jobs": {}}
    assert trigger_problems("check.yml", stacked_ok) == []
    filtered = {"on": {"pull_request": PULL_REQUEST | {"branches": ["main"]}}, "jobs": {}}
    assert trigger_problems("check.yml", filtered) == [
        "check.yml filters pull requests by branch, which skips stacked pull requests"
    ]


def test_push_never_starts_checks_or_releases() -> None:
    main = yaml.safe_load("on:\n  push:\n    branches: [main]\njobs: {}\n")
    assert trigger_problems("check.yml", main) == ["check.yml starts on push"]
    assert trigger_problems("release.yml", main) == ["release.yml starts on push"]


def test_release_starts_only_by_hand() -> None:
    publish = {
        "environment": "release",
        "steps": [{"run": "uv run --project ci --locked ci release publish --publish"}],
    }
    assert trigger_problems(
        "release.yml", {"on": {"workflow_dispatch": None, "pull_request": None}, "jobs": {"publish": publish}}
    ) == [
        "release.yml starts on pull_request",
        "release.yml publishes, so it starts only by hand",
    ]
    by_hand = {"on": {"workflow_dispatch": None}, "jobs": {"upload": {"environment": {"name": "release"}, "steps": []}}}
    assert trigger_problems("release.yml", by_hand) == []
    assert trigger_problems("release.yml", by_hand | {"on": {"workflow_run": None}}) == [
        "release.yml starts on workflow_run",
        "release.yml publishes, so it starts only by hand",
    ]


def draft_problems(name: str, workflow: dict) -> list[str]:
    if "pull_request" not in triggers(workflow):
        return []
    found = []
    for job_name, defined in workflow["jobs"].items():
        condition = defined.get("if")
        if job_name == VERDICT:
            if condition != GATE_CONDITION:
                found.append(f"{name} skips {job_name} on a draft pull request, which GitHub counts as a pass")
            elif CHANGES not in needs(defined) or defined["steps"][-1]["with"]["allowed-skips"] != ALLOWED_SKIPS:
                found.append(f"{name} must reject a draft with a skipped changes job")
        elif job_name == "root":
            if condition is not None:
                found.append(f"{name} must scan the repository on drafts")
        elif condition != READY and not str(condition or "").startswith(f"({READY}) && "):
            found.append(f"{name} runs {job_name} on a draft pull request")
    return found


@pytest.mark.parametrize("path", WORKFLOWS, ids=lambda path: path.name)
def test_drafts_run_repository_checks_and_still_fail_the_gate(path: Path) -> None:
    assert draft_problems(path.name, yaml.safe_load(read(path))) == []


def gate_problems(workflow: dict) -> list[str]:
    found = []
    on = workflow.get("on", workflow.get(True, {}))
    if any(key in (on.get("pull_request") or {}) for key in ("paths", "paths-ignore")):
        found.append("check.yml filters pull requests by path, which leaves its required checks pending")
    jobs = workflow["jobs"]
    if set(jobs) != {*GATED, VERDICT}:
        found.append(f"check.yml runs {sorted(jobs)}, not {sorted([*GATED, VERDICT])}")
    changes = jobs.get(CHANGES, {})
    changes_run_steps = [step for step in changes.get("steps", []) if "run" in step]
    if [step.get("run") for step in changes_run_steps] != [CHANGES_RUN]:
        found.append(f"{CHANGES} must run `{CHANGES_RUN}`")
    if len(changes_run_steps) != 1 or changes_run_steps[0].get("env") != CHANGES_ENV:
        found.append(f"{CHANGES} must pass {CHANGES_ENV} via env:")
    if changes.get("outputs") != CHANGES_OUTPUTS:
        found.append(f"{CHANGES} must hand on {sorted(CHANGES_OUTPUTS)}")
    found += [
        f"{name} waits for {needs(each)}"
        for name, each in jobs.items()
        if name != VERDICT and needs(each) != ([CHANGES] if name in DECIDED else [])
    ]
    found += [
        f"{name} is skipped when {each.get('if')}"
        for name, each in jobs.items()
        if name != VERDICT and each.get("if") != CONDITIONS.get(name)
    ]
    if jobs["check-lint"]["strategy"]["matrix"] != {"product": "${{ fromJSON(needs.changes.outputs.lint_products) }}"}:
        found.append("check-lint must run for every selected lint product")
    if jobs["check-architecture"]["strategy"]["matrix"] != {"product": PRODUCTS_MATRIX}:
        found.append("check-architecture must run each changed product")
    if jobs["check-gates"]["strategy"] != {
        "fail-fast": False,
        "matrix": {
            "workspace": WORKSPACES_MATRIX,
            "suite": ["diagnostics", "diagnostics-all", "feature-matrix", "resolution"],
        },
    }:
        found.append("check-gates must run each workspace gate independently")
    if jobs["check-msrv"]["strategy"]["matrix"] != {"include": "${{ fromJSON(needs.changes.outputs.msrv) }}"}:
        found.append("check-msrv must run each changed workspace")
    if jobs["check-tests"]["strategy"] != {
        "fail-fast": False,
        "matrix": {"include": "${{ fromJSON(needs.changes.outputs.release_tests) }}"},
    }:
        found.append("check-tests must run every Linux suite independently for each changed workspace")
    if jobs.get("check-perf", {}).get("strategy", {}).get("matrix") != {"product": PERF_PRODUCTS_MATRIX}:
        found.append("check-perf must run each changed perf product")
    gate = jobs.get(VERDICT, {})
    if gate.get("if") != GATE_CONDITION or needs(gate) != GATED:
        found.append(f"gate must wait for {GATED}")
    steps = gate.get("steps", [{}])
    if len(steps) != 1 or steps[0].get("with") != {"jobs": "${{ toJSON(needs) }}", "allowed-skips": ALLOWED_SKIPS}:
        found.append("gate may let only the jobs changes left nothing to run skip")
    return found


def test_check_yml_is_a_parallel_product_scoped_gate() -> None:
    workflow = yaml.safe_load(read(DIRECTORY / "check.yml"))
    assert gate_problems(workflow) == []
    jobs = workflow["jobs"]
    assert list(jobs) == [*GATED, VERDICT]
    assert jobs["check-gates"]["name"] == "check-gates (${{ matrix.workspace.product }}, ${{ matrix.suite }})"
    assert jobs["check-tests"]["name"] == "check-tests (${{ matrix.product }}, ${{ matrix.suite }})"
    # changes runs directly on runner python3 without setup-python or setup-uv overhead.
    changes_uses = [step.get("uses", "") for step in jobs["changes"]["steps"]]
    assert not any(u.startswith(("actions/setup-python@", "astral-sh/setup-uv@")) for u in changes_uses)
    # pull-request and root install NO Rust, Node, Go, or mold.
    for light in ("pull-request", "root"):
        uses = [step.get("uses", "") for step in jobs[light]["steps"]]
        runs = [step.get("run", "") for step in jobs[light]["steps"]]
        assert not any(
            u.startswith(("rui314/setup-mold@", "actions/setup-node@", "actions/setup-go@")) for u in uses
        ), light
        assert not any("rustup" in r for r in runs), light
    # check-lint runs only fast quality checks (cargo-fmt, tastemaker, cargo-deny): NO mold, Node, Go, or rust-cache.
    lint_steps = jobs["check-lint"]["steps"]
    lint_uses = [step.get("uses", "") for step in lint_steps]
    assert not any(
        u.startswith(("rui314/setup-mold@", "actions/setup-node@", "actions/setup-go@", "Swatinem/rust-cache@"))
        for u in lint_uses
    )
    (seed,) = [
        step
        for step in lint_steps
        if step.get("with", {}).get("path") == "projects/${{ matrix.product }}/.tastemaker_cache"
    ]
    assert seed["uses"].startswith("actions/cache@") and "if" not in seed
    assert "tastemaker.lock" in seed["with"]["key"]
    assert seed["with"]["key"] == seed["with"]["restore-keys"] + "${{ github.sha }}"
    lint_install = next(
        step
        for step in lint_steps
        if step.get("run") == "uv run --script tools/install.py --profile pr-lint --no-build"
    )
    assert "PRODUCT" not in lint_install.get("env", {})
    lint_checks = [step for step in lint_steps if " suite --hosted" in step.get("run", "")]
    assert lint_checks == [
        {
            "env": {"PRODUCT": "${{ matrix.product }}"},
            "run": 'uv run --project ci --locked ci lint_architecture suite --hosted --timings --root "projects/$PRODUCT" --groups lint',
        }
    ]
    # check-architecture runs cached custom tools/lints per touched product: mold + pr-dylint, NO Node/Go/rust-cache.
    dylint_steps = jobs["check-architecture"]["steps"]
    dylint_uses = [step.get("uses", "") for step in dylint_steps]
    assert any(u.startswith("rui314/setup-mold@") for u in dylint_uses)
    assert not any(
        u.startswith(("actions/setup-node@", "actions/setup-go@", "Swatinem/rust-cache@")) for u in dylint_uses
    )
    dylint_install = next(
        step
        for step in dylint_steps
        if step.get("run") == "uv run --script tools/install.py --profile pr-dylint --no-build"
    )
    assert "PRODUCT" not in dylint_install.get("env", {})
    assert [step for step in dylint_steps if " suite --hosted" in step.get("run", "")] == [
        {
            "env": {"PRODUCT": "${{ matrix.product }}"},
            "run": 'uv run --project ci --locked ci lint_architecture suite --hosted --timings --root "projects/$PRODUCT" --groups architecture-rules',
        }
    ]
    # Fetch full history for merge-base comparisons.
    for diffing in ("changes", "pull-request", "root", "check-cross-os", "crate", "check-perf"):
        checkout = next(step for step in jobs[diffing]["steps"] if step.get("uses", "").startswith("actions/checkout@"))
        assert checkout.get("with", {}).get("fetch-depth") == 0, diffing
    # No raw `${{ github.base_ref }}`, `${{ inputs.product }}`, `${{ matrix.product }}`, or `${{ matrix.crate }}` interpolation inside any `run:` step of check.yml.
    for job_name, defined in jobs.items():
        for step in defined.get("steps", []):
            cmd = str(step.get("run", ""))
            for expr in re.findall(r"\$\{\{.*?\}\}", cmd):
                assert "github.base_ref" not in expr, (
                    f"check.yml:{job_name} interpolates github.base_ref directly in run:"
                )
                assert "inputs.product" not in expr, (
                    f"check.yml:{job_name} interpolates inputs.product directly in run:"
                )
                assert "matrix.product" not in expr, (
                    f"check.yml:{job_name} interpolates matrix.product directly in run:"
                )
                assert "matrix.crate" not in expr, f"check.yml:{job_name} interpolates matrix.crate directly in run:"
    for rust_job in ("check-gates", "check-msrv", "check-perf"):
        steps = jobs[rust_job]["steps"]
        assert not any(step.get("uses", "").startswith(("actions/setup-node@", "actions/setup-go@")) for step in steps)
    # Only the Tastemaker CLI sample builds need Node and Go.
    crate_steps = jobs["crate"]["steps"]
    node_steps = [step for step in crate_steps if step.get("uses", "").startswith("actions/setup-node@")]
    go_steps = [step for step in crate_steps if step.get("uses", "").startswith("actions/setup-go@")]
    expected_cli_condition = "matrix.product == 'tastemaker' && contains(format(',{0},', matrix.groups), ',crate/cli,')"
    assert len(node_steps) == 1 and node_steps[0].get("if") == expected_cli_condition
    assert len(go_steps) == 1 and go_steps[0].get("if") == expected_cli_condition
    crate_install = next(
        step
        for step in crate_steps
        if step.get("run") == "uv run --script tools/install.py --profile pr-crate --no-build"
    )
    assert "PRODUCT" not in crate_install["env"]
    assert [step for step in crate_steps if " suite --hosted" in step.get("run", "")] == [
        {
            "env": {
                "PRODUCT": "${{ matrix.product }}",
                "CI_PACKAGES": "${{ matrix.package }}",
                "CHECK_GROUPS": "${{ matrix.groups }},test-benches,test-bdd",
            },
            "run": 'uv run --project ci --locked ci unit_test suite --hosted --timings --root "projects/$PRODUCT" --groups "$CHECK_GROUPS"',
        }
    ]
    expected_runs = {
        "check-perf": (
            'uv run --project ci --locked ci performance suite --hosted --timings --root "projects/$PRODUCT" --groups '
            "${{ github.event_name == 'pull_request' && 'pr-perf --diff \"origin/$BASE_REF\"' || 'pr-perf-main' }}"
        ),
    }
    for job_name, expected_run in expected_runs.items():
        check_steps = [step for step in jobs[job_name]["steps"] if " suite --hosted" in step.get("run", "")]
        assert check_steps == [
            {
                "env": {"BASE_REF": "${{ github.base_ref }}", "PRODUCT": "${{ matrix.product }}"},
                "run": expected_run,
            }
        ], job_name
    assert [step["run"] for step in jobs["pull-request"]["steps"] if " suite --hosted" in step.get("run", "")] == [
        "uv run --project ci --locked ci lint_code suite --hosted --root . --groups pull-request"
    ]


def test_nightly_verification_requires_product_opt_in() -> None:
    rows = groups_composition.matrix().suites(groups_composition.build_suites().suite_rows("all"))
    for product in PRODUCTS:
        tools = tomllib.loads(read(ROOT / "projects" / product / "asymptote.toml"))["tools"]
        for group, operation in (("model-check", "model_check proofs"), ("fuzz", "fuzz corpus")):
            declared = [tool for tool in tools if group in tool["groups"]]
            runners = [tool for tool in tools if tool["run"][-2:] == operation.split()]
            assert declared == runners, (product, group)
            selected = [row for row in rows if row["product"] == product and row["group"] == group]
            assert len(selected) == len(declared) <= 1
            if declared:
                assert declared[0]["groups"] == [group]
                assert declared[0]["run"] == [
                    "uv",
                    "run",
                    "--project",
                    "../../ci",
                    "--locked",
                    "ci",
                    *operation.split(),
                ]
                assert selected[0]["profile"] == group
                assert selected[0]["selector"] == f"--groups={group}"
                assert selected[0]["runner"] == "ubuntu-26.04"


def test_nightly_runs_only_tool_audits_at_the_root() -> None:
    rows = groups_composition.matrix().suites(groups_composition.build_suites().suite_rows("all"))
    assert [(row["group"], row.get("tool")) for row in rows if row["root"] == "."] == [("tool-audit", None)]
    tools = tomllib.loads(read(ROOT / "asymptote.toml"))["tools"]
    assert {tool["id"] for tool in tools if "tool-audit" in tool["groups"]} == {
        "global-tool-dependencies",
        "instrumentation-package",
        "instrumentation-off",
    }


def test_nightly_yml_covers_only_nightly_exclusive_checks() -> None:
    workflow = yaml.safe_load(read(DIRECTORY / "nightly.yml"))
    on = workflow["on" if "on" in workflow else True]
    assert on["schedule"] == [{"cron": "0 3 * * *"}]
    assert "workflow_dispatch" in on
    assert list(workflow["jobs"]) == ["groups", "check", "cross-os"]
    (planner,) = [step for step in workflow["jobs"]["groups"]["steps"] if "run" in step]
    assert planner["run"] == 'uv run --project ci --locked ci changed_scope suites --product="$INPUT_PRODUCT"'
    assert planner["env"] == {"INPUT_PRODUCT": "${{ inputs.product }}"}
    job = workflow["jobs"]["check"]
    assert job["strategy"] == {"fail-fast": False, "matrix": {"include": "${{ fromJSON(needs.groups.outputs.rows) }}"}}
    assert [step["run"] for step in job["steps"] if "run" in step] == [
        "rustup toolchain install",
        NIGHTLY_INSTALL,
        NIGHTLY_CHECK,
    ]
    rows = groups_composition.matrix().suites(groups_composition.build_suites().suite_rows("all"))
    assert {row["product"] for row in rows} == {"root", *PRODUCTS}
    runners = {row["runner"] for row in rows}
    assert runners == {"ubuntu-26.04", "ubuntu-26.04-arm"}
    (cache,) = [
        step for step in workflow["jobs"]["check"]["steps"] if step.get("uses", "").startswith("Swatinem/rust-cache@")
    ]
    assert cache["with"]["save-if"] == "${{ matrix.group != 'mutations' }}"
    groups = {row["group"] for row in rows}
    assert groups - {"model-check", "fuzz"} == {
        "tool-audit",
        "32bit",
        "cpu-instructions",
        "benchmarks",
        "mutations",
    }
    ryo_32bit = next(row for row in rows if row["label"] == "ryo-32bit")
    assert ryo_32bit["group"] == "32bit"
    ryo_cpu = next(row for row in rows if row["label"] == "ryo-cpu-instructions")
    assert ryo_cpu["runner"] == "ubuntu-26.04-arm"
    assert ryo_cpu["group"] == ryo_cpu["profile"] == "cpu-instructions"
    for row in rows:
        assert row["selector"] == (
            f"--tool={row['tool']}" if row["group"] == "mutations" else f"--groups={row['group']}"
        )
    for product in PRODUCTS:
        product_mutants = [row["tool"] for row in rows if row["product"] == product and row["group"] == "mutations"]
        declared_mutants = [
            tool["id"].replace("mutants/", "mutations/")
            for tool in tomllib.loads(read(ROOT / f"projects/{product}/asymptote.toml"))["tools"]
            if "mutants" in tool["groups"]
        ]
        assert product_mutants == declared_mutants and product_mutants, product
    assert [step for step in workflow["jobs"]["check"]["steps"] if " suite --hosted" in step.get("run", "")] == [
        {
            "env": {
                "ROOT": "${{ matrix.root }}",
                "FEATURE": "${{ matrix.feature }}",
                "SELECTOR": "${{ matrix.selector }}",
            },
            "run": NIGHTLY_CHECK,
        }
    ]


def test_nightly_checks_every_selected_crate_on_macos() -> None:
    jobs = yaml.safe_load(read(DIRECTORY / "nightly.yml"))["jobs"]
    assert jobs["groups"]["outputs"]["cross_os"] == "${{ steps.groups.outputs.cross_os }}"
    job = jobs["cross-os"]
    assert job["needs"] == "groups"
    assert job["runs-on"] == "macos-26"
    assert job["strategy"] == {
        "fail-fast": False,
        "max-parallel": 5,
        "matrix": {"include": "${{ fromJSON(needs.groups.outputs.cross_os) }}"},
    }
    assert job["defaults"]["run"]["shell"] == "bash"
    steps = job["steps"]
    assert steps[0]["with"]["fetch-depth"] == 0
    assert not any("setup-mold" in step.get("uses", "") for step in steps)
    (python_setup,) = [step for step in steps if step.get("uses", "").startswith("actions/setup-python@")]
    assert python_setup["with"]["python-version"] == "3.12.10"
    for action in ("actions/setup-node@", "actions/setup-go@"):
        setup = next(step for step in steps if step.get("uses", "").startswith(action))
        assert setup["if"] == "matrix.product == 'tastemaker' && matrix.crate == 'cli'"
    (cache,) = [step["with"] for step in steps if step.get("uses", "").startswith("Swatinem/rust-cache@")]
    assert cache["save-if"] == "${{ matrix.first }}"
    assert cache["shared-key"] == "${{ runner.os }}-${{ runner.arch }}-${{ matrix.product }}"
    assert cache["workspaces"] == "projects/${{ matrix.product }} -> ../../target"
    install = next(step for step in steps if "tools/install.py" in step.get("run", ""))
    assert install["run"] == "uv run --script tools/install.py --profile pr-cross --no-build"
    assert install["env"]["API"] == "${{ contains(matrix.groups, ',api') }}"
    restore, save = [step for step in steps if step.get("uses", "").startswith("actions/cache/")]
    assert restore["id"] == "cargo_bin_cache"
    assert restore["with"] == save["with"]
    assert all(
        field in save["with"]["key"] for field in ("matrix.product", install["env"]["API"], "runner.os", "runner.arch")
    )
    assert save["if"] == "matrix.writer && steps.cargo_bin_cache.outputs.cache-hit != 'true'"
    assert steps[-1] == {
        "env": {
            "PRODUCT": "${{ matrix.product }}",
            "CI_PACKAGES": "${{ matrix.package }}",
            "CHECK_GROUPS": "${{ matrix.groups }}",
        },
        "run": 'uv run --project ci --locked ci acceptance_test suite --hosted --timings --root "projects/$PRODUCT" --groups "$CHECK_GROUPS"',
    }
    planner = groups_composition.build_suites()
    for product in PRODUCTS:
        rows = planner.cross_os_rows(product)
        assert [(row["crate"], row["package"]) for row in rows] == list(manifest_factory.new(ROOT).crates(product))
        api = suites_factory.new(ROOT).api_package(product)
        assert [row["groups"] for row in rows] == [
            "cross-os,api" if row["package"] == api else "cross-os" for row in rows
        ]


def test_nightly_verification_caches_and_crash_upload_are_scoped() -> None:
    job = yaml.safe_load(read(DIRECTORY / "nightly.yml"))["jobs"]["check"]
    steps = job["steps"]
    (setup,) = [step for step in steps if step.get("run") == NIGHTLY_INSTALL]
    caches = {step["with"]["path"]: step for step in steps if step.get("uses", "").startswith("actions/cache@")}
    assert job["env"]["MODEL_CHECK_HOME"] == "~/.cache/idiomatic/model-check"
    model_check = caches["${{ env.MODEL_CHECK_HOME }}"]
    assert model_check["if"] == "matrix.group == 'model-check'"
    assert model_check["with"]["key"].startswith("model-check-")
    assert "hashFiles('tools/install.py')" in model_check["with"]["key"]
    assert "restore-keys" not in model_check["with"]
    assert steps.index(model_check) < steps.index(setup)
    corpus = caches["${{ matrix.root }}/fuzz/corpus"]
    assert corpus["if"] == "matrix.group == 'fuzz'"
    prefix = corpus["with"]["restore-keys"]
    assert prefix == "fuzz-corpus-${{ matrix.product }}-"
    assert corpus["with"]["key"] == prefix + "${{ github.run_id }}-${{ github.run_attempt }}"
    (upload,) = [step for step in steps if step.get("with", {}).get("path") == "${{ matrix.root }}/fuzz/artifacts"]
    assert upload["uses"].startswith(UPLOAD)
    assert upload["if"] == "failure() && matrix.group == 'fuzz'"
    assert "matrix.product" in upload["with"]["name"]
    (check,) = [step for step in steps if step.get("run") == NIGHTLY_CHECK]
    assert steps.index(corpus) < steps.index(check) < steps.index(upload)


class Changed:
    def __init__(self, paths: tuple[str, ...]) -> None:
        self.changed = paths

    def paths(self, base: str = "") -> tuple[str, ...]:
        return self.changed


def changed(*paths: str, event: str = "pull_request", product: str = "") -> ChangesPlan:
    parts = changes_composition.ChangesParts(
        diff=Changed(paths),
        builds=builds_factory.new(ROOT),
        manifest=manifest_factory.new(ROOT),
        groups=suites_factory.new(ROOT),
    )
    return changes_composition.compose_changes(parts).run(ChangesRequest(event, product))


def test_product_scoped_pr_selection() -> None:
    manifest = manifest_factory.new(ROOT)
    all_ryo = tuple(ChangesCrateTarget("ryo", short) for short, _ in manifest.crates("ryo"))
    all_tm = tuple(ChangesCrateTarget("tastemaker", short) for short, _ in manifest.crates("tastemaker"))
    all_asy = tuple(ChangesCrateTarget("asymptote", short) for short, _ in manifest.crates("asymptote"))
    assert len(all_ryo) == 32
    assert [c.crate for c in all_tm] == ["values", "core", "cli"]
    assert [c.crate for c in all_asy] == ["values", "core", "cli"]
    # Only the SDK changes. CHANGELOG.md is documentation.
    ryo_sdk = changed("projects/ryo/crates/edges/sdk/src/lib.rs", "projects/ryo/CHANGELOG.md")
    assert ryo_sdk == ChangesPlan(
        products=("ryo",),
        affected_crates=(ChangesCrateTarget("ryo", "sdk"),),
        perf_products=("ryo",),
        skips=(),
    )
    # Product README edits fail closed so executable README tests (`tests/readme.rs`, `schemas_test.rs`) always run.
    assert changed("projects/ryo/README.md").crates == all_ryo
    assert changed("projects/asymptote/README.md").crates == all_asy
    # Ryo operators PR closes over operators -> engine -> query -> sdk, and query closes over query -> sdk.
    ryo_operators = changed("projects/ryo/crates/kernel/operators/src/lib.rs")
    assert [c.crate for c in ryo_operators.crates] == ["operators", "engine", "query", "sdk"]
    ryo_query = changed("projects/ryo/crates/workflows/query/src/lib.rs")
    assert [c.crate for c in ryo_query.crates] == ["query", "sdk"]
    # SDK callers choose their providers.
    ryo_css = changed("projects/ryo/crates/languages/providers/adapters/css/src/lib.rs")
    assert [c.crate for c in ryo_css.crates] == ["css"]
    gate = changes_composition.build_changes()
    assert gate.workspace_rows(ryo_css)[0]["packages"] == "idiomatic-sh-ryo-css"
    assert gate.workspace_rows(ryo_sdk)[0]["packages"] == "idiomatic-sh-ryo-sdk"
    assert gate.workspace_rows(changed("projects/ryo/Cargo.lock"))[0]["packages"] == ""
    # E2E-gate-only PR runs Ryo workspace checks without crate shards.
    assert changed("tools/perf/e2e-gate/runner/src/gate.rs") == ChangesPlan(
        products=("ryo",), affected_crates=(), perf_products=("ryo",), skips=("cross-os", "coverage", "crate")
    )
    assert changed("tools/perf/e2e-gate/runner/src/main.rs") == ChangesPlan(
        products=("ryo",), affected_crates=(), perf_products=("ryo",), skips=("cross-os", "coverage", "crate")
    )
    # README-only or skill-only PR runs ZERO products and skips every decided job.
    assert changed("README.md", "LICENSE") == ChangesPlan(
        products=(), affected_crates=(), perf_products=(), skips=OPERATIONS
    )
    assert changed(".agents/skills/asymptote/SKILL.md") == ChangesPlan(
        products=(), affected_crates=(), perf_products=(), skips=OPERATIONS
    )
    # Asymptote CLI-only PR runs ONLY asymptote/cli and skips check-perf.
    assert changed("projects/asymptote/cli/src/main.rs") == ChangesPlan(
        products=("asymptote",),
        affected_crates=(ChangesCrateTarget("asymptote", "cli"),),
        perf_products=(),
        skips=("performance",),
    )
    # Tastemaker CLI-only PR runs ONLY tastemaker/cli and skips check-perf.
    assert changed("projects/tastemaker/cli/src/main.rs") == ChangesPlan(
        products=("tastemaker",),
        affected_crates=(ChangesCrateTarget("tastemaker", "cli"),),
        perf_products=(),
        skips=("performance",),
    )
    assert changed(
        "ci/src/ci/core/release/inbound/use_cases/dispatch/use_case.py",
        "ci/tests/integration_test.py",
        "ci/tastemaker/package.toml",
    ) == ChangesPlan(products=(), affected_crates=(), perf_products=(), skips=OPERATIONS)
    assert changed(
        "ci/src/ci/core/release/outbound/publish/adapters/cargo/adapter.py", "projects/ryo/Cargo.toml"
    ) == ChangesPlan(products=("ryo",), affected_crates=all_ryo, perf_products=("ryo",), skips=())
    # Harness changes add only the first declared crate of each product.
    all_crates = (*all_ryo, *all_tm, *all_asy)
    for harness in (
        "tastemaker.toml",
        "asymptote.toml",
        ".github/workflows/check.yml",
        ".github/workflows/nightly.yml",
        ".github/actionlint.yaml",
        "ci/src/ci/kernel/packages/adapters/cargo/adapter.py",
        "ci/src/ci/core/changed_scope/domain/changes/service.py",
        "ci/src/ci/core/changed_scope/outbound/suites/adapters/file/adapter.py",
        "ci/src/ci/kernel/products/domain/types.py",
    ):
        plan = changed(harness)
        assert plan.crates == (all_ryo[0], all_tm[0], all_asy[0])
        assert plan.lint_products == plan.architecture_products == PRODUCTS
        assert plan.affected_crates == plan.products == ()
        assert plan.skips == ("coverage", "gates", "tests", "msrv", "performance")
    mixed = changed("ci/uv.lock", "projects/ryo/crates/kernel/operators/src/lib.rs")
    assert mixed.affected_crates == ryo_operators.crates
    assert mixed.crates == (*ryo_operators.crates, all_ryo[0], all_tm[0], all_asy[0])
    for event in ("push", "workflow_dispatch"):
        assert changed(event=event) == ChangesPlan(PRODUCTS, all_crates, PERF_PRODUCTS, ())
    for ryo_tooling_path in (
        "tools/perf/instrumentation/interface/src/lib.rs",
        "tools/perf/runners/replay/src/lib.rs",
    ):
        plan = changed(ryo_tooling_path)
        assert plan.products == ("ryo",)
        assert plan.perf_products == ("ryo",)
        assert plan.crates and all(item.product == "ryo" for item in plan.crates)
        assert plan.skips == ()
    for shared_path in (
        "rust-toolchain.toml",
        "tools/install.py",
        "tools/lints/src/lib.rs",
    ):
        assert changed(shared_path) == ChangesPlan(
            products=PRODUCTS,
            affected_crates=all_crates,
            perf_products=PERF_PRODUCTS,
            skips=(),
        )
    assert changed(event="workflow_dispatch", product="asymptote") == ChangesPlan(
        products=("asymptote",),
        affected_crates=all_asy,
        perf_products=(),
        skips=("performance",),
    )
    assert changed(event="workflow_dispatch", product="ryo") == ChangesPlan(
        products=("ryo",),
        affected_crates=all_ryo,
        perf_products=("ryo",),
        skips=(),
    )


def test_every_top_level_path_is_shared_or_the_root_s_alone() -> None:
    # Include new settings and omit removed ones when running against unstaged changes.
    tracked = set(
        subprocess.run(["git", "ls-files", "-z"], cwd=ROOT, check=True, capture_output=True, text=True).stdout.split(
            "\0"
        )
    )
    untracked = subprocess.run(
        ["git", "ls-files", "-oz", "--exclude-standard"], cwd=ROOT, check=True, capture_output=True, text=True
    )
    deleted = subprocess.run(["git", "ls-files", "-dz"], cwd=ROOT, check=True, capture_output=True, text=True)
    tracked.difference_update(deleted.stdout.split("\0"))
    paths = tracked.union(untracked.stdout.split("\0"))
    tops = {path.partition("/")[0] for path in paths if path}
    shared = set(SHARED)
    root = {*ROOT_ONLY, *ROOT_ONLY_DIRS}
    assert tops <= shared | root | {"projects"}
    assert shared | root <= {path.partition("/")[0] for path in tracked}
    assert set(ROOT_ONLY) | ROOT_ONLY_CI_FILES <= tracked
    for directory in ROOT_ONLY_DIRS:
        assert any(path.startswith(f"{directory}/") for path in tracked)
    assert not shared & root
    assert [prefix for prefix in ROOT_ONLY_CI_PREFIXES if not any(path.startswith(prefix) for path in tracked)] == []
    gate = changes_composition.build_changes()
    for product in PRODUCTS:
        declared = {
            group
            for tool in tomllib.loads(read(ROOT / "projects" / product / "asymptote.toml"))["tools"]
            for group in tool["groups"]
        }
        emitted = {
            selector(Suite(".", row["suite"], False, False, False, None))
            for row in gate.release_test_rows(changed(event="workflow_dispatch", product=product))
        }
        assert emitted <= declared, (product, sorted(emitted - declared))


def test_root_runs_only_the_repository_s_own_groups_on_every_event() -> None:
    jobs = yaml.safe_load(read(DIRECTORY / "check.yml"))["jobs"]
    root = jobs["root"]
    assert "if" not in root and "needs" not in root
    assert [step["run"] for step in root["steps"] if " suite --hosted" in step.get("run", "")] == [
        "uv run --project ci --locked ci lint_architecture suite --hosted --timings --root . --groups repository-verification"
    ]
    root_groups = {g for tool in tomllib.loads(read(ROOT / "asymptote.toml"))["tools"] for g in tool["groups"]}
    assert {"repository", "repository-check", "tool-audit", "pull-request"} <= root_groups
    for manifest in sorted(ROOT.glob("projects/*/asymptote.toml")):
        product_groups = {g for tool in tomllib.loads(read(manifest))["tools"] for g in tool["groups"]}
        assert not root_groups & product_groups, manifest


def test_release_yml_uses_hexagonal_dispatch_and_publish_with_zero_bash_loops() -> None:
    workflow = yaml.safe_load(read(DIRECTORY / "release.yml"))
    jobs = workflow["jobs"]
    dispatch_runs = [step["run"] for step in jobs["dispatch"]["steps"] if "run" in step]
    assert dispatch_runs == ['uv run --project ci --locked ci release dispatch --commit="$COMMIT" --product="$PRODUCT"']
    (dispatching,) = [step for step in jobs["dispatch"]["steps"] if "ci release dispatch" in step.get("run", "")]
    assert dispatching["env"] == {
        "COMMIT": "${{ github.sha }}",
        "GH_TOKEN": "${{ github.token }}",
        "PRODUCT": "${{ inputs.product }}",
    }
    publish = jobs["publish"]
    publish_runs = [
        step["run"] for step in publish["steps"] if "run" in step and not SETUP.fullmatch(step["run"].strip())
    ]
    assert publish_runs == [
        'uv run --project ci --locked ci release publish --dist dist --product="$PRODUCT" --publish'
    ]
    (uploading,) = [step for step in publish["steps"] if "ci release publish" in step.get("run", "")]
    assert uploading["env"] == {
        "CARGO_REGISTRY_TOKEN": "${{ steps.crates-io.outputs.token }}",
        "GH_TOKEN": "${{ github.token }}",
        "PRODUCT": "${{ inputs.product }}",
    }
    assert "secrets." not in read(DIRECTORY / "release.yml")
    assert publish["environment"] == "release"
    assert publish["permissions"]["id-token"] == "write"
    assert PRODUCTS.index("ryo") < PRODUCTS.index("tastemaker")


def test_synchronize_uses_the_base_branch_even_with_a_before_sha() -> None:
    workflow = yaml.safe_load(read(DIRECTORY / "check.yml"))
    changes = next(step for step in workflow["jobs"]["changes"]["steps"] if step.get("id") == "changes")
    assert changes["env"]["BASE_REF"] == "${{ github.base_ref }}"


def test_shared_tastemaker_definitions_lint_and_check_architecture_across_products() -> None:
    jobs = yaml.safe_load(read(DIRECTORY / "check.yml"))["jobs"]
    assert jobs["check-lint"]["strategy"]["matrix"] == {
        "product": "${{ fromJSON(needs.changes.outputs.lint_products) }}"
    }
    selection = changes_composition.build_changes()
    plan = changed("tastemaker/specs/ci/0.3.12/spec.toml")
    assert plan.lint_products == plan.architecture_products == PRODUCTS
    assert plan.products == plan.cross_os_crates == plan.coverage_crates == ()
    assert [row["groups"] for row in selection.crate_rows(plan.crates)] == ["crate/core,crate/cli"]
    assert all(item.product == "tastemaker" for item in plan.crates)
    assert selection.release_test_rows(plan) == selection.workspace_rows(plan) == []
    assert changes_composition.matrix().jobs(plan.skips) == (
        "check-cross-os",
        "check-coverage",
        "check-gates",
        "check-tests",
        "check-msrv",
        "check-perf",
    )


def test_benchmark_rules_run_the_tastemaker_memory_ratchet():
    plan = changed("tastemaker/benchmarks/package.toml")
    assert plan.products == ("tastemaker",)
    assert "tests" not in plan.skips
    assert {"product": "tastemaker", "suite": "memory"} in changes_composition.build_changes().release_test_rows(plan)


def test_release_tests_run_independent_suites() -> None:
    job = yaml.safe_load(read(DIRECTORY / "check.yml"))["jobs"]["check-tests"]
    assert job["strategy"] == {
        "fail-fast": False,
        "matrix": {"include": "${{ fromJSON(needs.changes.outputs.release_tests) }}"},
    }
    assert job["steps"][-1]["env"] == {"PRODUCT": "${{ matrix.product }}", "CHECK_GROUPS": "${{ matrix.suite }}"}
    selection = changes_composition.build_changes()
    plan = selection.run(ChangesRequest("workflow_dispatch", "tastemaker"))
    assert selection.release_test_rows(plan) == [
        {"product": "tastemaker", "suite": "documentation"},
        {"product": "tastemaker", "suite": "smoke"},
        {"product": "tastemaker", "suite": "memory"},
    ]


def test_check_batches_affected_crates_into_one_job_per_product_on_every_runner() -> None:
    check = yaml.safe_load(read(DIRECTORY / "check.yml"))
    assert triggers(check) == {"pull_request", "workflow_dispatch"}
    on = check.get("on", check.get(True))
    assert "push" not in on
    assert on["workflow_dispatch"] is None
    assert check["concurrency"] == {
        "group": "check-${{ github.event_name }}-${{ github.event.pull_request.number || github.ref }}",
        "cancel-in-progress": True,
    }
    jobs = check["jobs"]
    crates = "${{ fromJSON(needs.changes.outputs.crates) }}"
    cross_os = "${{ fromJSON(needs.changes.outputs.cross_os) }}"
    assert jobs["crate"]["name"] == "crate (${{ matrix.product }})"
    assert jobs["check-coverage"]["name"] == "check-coverage (${{ matrix.product }})"
    assert jobs["check-cross-os"]["name"] == "check-cross-os (${{ matrix.crate.product }}, ${{ matrix.runner }})"
    assert jobs["crate"]["strategy"] == {"fail-fast": False, "matrix": {"include": crates}}
    assert jobs["check-coverage"]["strategy"] == {
        "fail-fast": False,
        "matrix": {"include": "${{ fromJSON(needs.changes.outputs.coverage) }}"},
    }
    for name in ("crate", "check-coverage"):
        assert jobs[name]["steps"][-1]["env"]["CI_PACKAGES"] == "${{ matrix.package }}"
    assert jobs["crate"]["runs-on"] == "ubuntu-26.04"
    assert jobs["crate"]["steps"][-1]["env"]["CHECK_GROUPS"] == "${{ matrix.groups }},test-benches,test-bdd"
    assert jobs["check-gates"]["strategy"]["matrix"]["suite"] == [
        "diagnostics",
        "diagnostics-all",
        "feature-matrix",
        "resolution",
    ]
    cross = jobs["check-cross-os"]
    assert cross["strategy"] == {
        "fail-fast": False,
        "matrix": {"crate": cross_os, "runner": ["ubuntu-26.04-arm", "windows-2025"]},
    }
    assert "macos-26" not in read(DIRECTORY / "check.yml")
    assert cross["steps"][-1]["env"] == {
        "PRODUCT": "${{ matrix.crate.product }}",
        "CI_PACKAGES": "${{ matrix.crate.package }}",
        "CHECK_GROUPS": "cross-os",
    }
    selection = changes_composition.build_changes()
    for product in ("ryo", "tastemaker", "asymptote"):
        plan = selection.run(ChangesRequest("workflow_dispatch", product))
        (row,) = selection.crate_rows(plan.crates)
        declared = manifest_factory.new(ROOT).crates(product)
        assert row == {
            "product": product,
            "groups": ",".join(f"crate/{short}" for short, _ in declared),
            "package": ",".join(package for _, package in declared),
            "first": True,
        }


def test_every_publishable_cargo_manifest_satisfies_crates_io_metadata_limits() -> None:
    """Catch crates.io 400 Bad Request metadata violations before tagging a release."""
    keyword_pattern = re.compile(r"^[A-Za-z][A-Za-z0-9_-]*$")
    manifests = [
        *sorted((ROOT / "projects").rglob("Cargo.toml")),
        ROOT / "tools/perf/instrumentation/interface/Cargo.toml",
    ]
    checked = 0
    for manifest in manifests:
        package = tomllib.loads(read(manifest)).get("package")
        if not package or package.get("publish") is False:
            continue
        checked += 1
        name = package["name"]
        keywords = package.get("keywords", [])
        categories = package.get("categories", [])
        description = package.get("description", "")
        assert len(keywords) <= 5, f"{name} ({manifest}) has {len(keywords)} keywords (crates.io max 5): {keywords}"
        for keyword in keywords:
            assert len(keyword) <= 20 and keyword_pattern.match(keyword), (
                f"{name} ({manifest}) has invalid crates.io keyword {keyword!r}"
            )
        assert len(categories) <= 5, f"{name} ({manifest}) has {len(categories)} categories (crates.io max 5)"
        assert description and len(description) <= 1000, f"{name} ({manifest}) has invalid crates.io description"
    assert checked >= 30


def test_manual_release_tags_verified_main_and_publishes_only_from_tags() -> None:
    check = yaml.safe_load(read(DIRECTORY / "check.yml"))
    verdict = check["jobs"]["gate"]["steps"][-1]
    assert verdict["uses"].startswith("re-actors/alls-green@")
    assert verdict["name"] == "Verified products ${{ needs.changes.outputs.products }}"
    assert check["jobs"]["changes"]["outputs"]["products"] == "${{ steps.changes.outputs.products }}"
    workflow = yaml.safe_load(read(DIRECTORY / "release.yml"))
    assert triggers(workflow) == {"workflow_dispatch"}
    inputs = workflow.get("on", workflow.get(True))["workflow_dispatch"]["inputs"]
    assert set(inputs) == {"product"}
    assert inputs["product"]["type"] == "choice" and inputs["product"]["required"] is True
    assert inputs["product"]["options"] == ["instrumentation", "ryo", "tastemaker", "asymptote"]
    assert workflow["permissions"] == {"contents": "read"}
    jobs = workflow["jobs"]
    assert set(jobs) == {"tag", "dispatch", "build", "publish"}
    assert not any(checks(job) for job in jobs.values())
    maintainer = "vars.RELEASE_MAINTAINER != '' && github.triggering_actor == vars.RELEASE_MAINTAINER"
    assert jobs["tag"]["if"] == "github.ref == 'refs/heads/main' && " + maintainer
    tagging = jobs["tag"]["steps"][-1]
    assert tagging["run"] == 'uv run --project ci --locked ci release tag --push --product="$PRODUCT"'
    assert tagging["env"] == {"PRODUCT": "${{ inputs.product }}", "GH_TOKEN": "${{ github.token }}"}
    assert needs(jobs["dispatch"]) == ["tag"]
    assert "if" not in jobs["dispatch"]
    read_checks = {"actions": "read", "contents": "write", "pull-requests": "read"}
    assert jobs["tag"]["permissions"] == read_checks
    assert jobs["dispatch"]["permissions"] == {"actions": "write", "checks": "read", "contents": "read"}
    assert jobs["publish"]["permissions"] == read_checks | {"id-token": "write"}
    for job in jobs.values():
        checkout = job["steps"][0]["with"]
        assert checkout == {"ref": "${{ github.sha }}", "persist-credentials": False}
    tagged = "github.ref_type == 'tag' && startsWith(github.ref_name, format('idiomatic-sh-{0}-v', inputs.product))"
    assert jobs["build"]["if"] == tagged + " && inputs.product != 'ryo' && inputs.product != 'instrumentation'"
    assert not needs(jobs["build"]) and not any("run" in step for step in jobs["build"]["steps"])
    publish = jobs["publish"]
    assert needs(publish) == ["build"]
    actor = "((" + maintainer + ") || (github.actor_id == '41898282' && github.triggering_actor == github.actor))"
    built = "!cancelled() && (((inputs.product == 'ryo' || inputs.product == 'instrumentation') && needs.build.result == 'skipped') || (inputs.product != 'ryo' && inputs.product != 'instrumentation' && needs.build.result == 'success'))"
    assert publish["if"] == f"{tagged} && {actor} && {built}"
    assert publish["environment"] == "release"
    assert publish["steps"][-1]["env"]["GH_TOKEN"] == "${{ github.token }}"
    assert (
        publish["steps"][-1]["run"]
        == 'uv run --project ci --locked ci release publish --dist dist --product="$PRODUCT" --publish'
    )
    assert "tools/install.py" not in read(DIRECTORY / "release.yml")


def test_cached_merge_checks_select_their_profiles_and_groups() -> None:
    jobs = yaml.safe_load(read(DIRECTORY / "check.yml"))["jobs"]
    cross = jobs["check-cross-os"]
    assert all("API" not in step.get("env", {}) for step in cross["steps"])
    assert cross["runs-on"] == "${{ matrix.runner }}"
    assert cross["defaults"]["run"]["shell"] == "bash"
    assert jobs["check-gates"]["steps"][-1]["env"]["CHECK_GROUPS"] == "${{ matrix.suite }}"
    for name, profile, groups, key in [
        ("check-cross-os", "pr-cross", '"$CHECK_GROUPS"', ""),
        ("check-gates", "pr-gates", '"$CHECK_GROUPS"', "gates-${{ matrix.suite }}-"),
        ("check-tests", "pr-tests", '"$CHECK_GROUPS"', "tests-${{ matrix.suite }}-"),
        ("check-coverage", "pr-coverage", "coverage", "llvm-cov-"),
        ("check-msrv", "pr-msrv", "msrv", "msrv-${{ matrix.msrv }}-"),
        ("crate", "pr-crate", '"$CHECK_GROUPS"', ""),
        ("check-perf", "pr-perf", None, "perf-"),
    ]:
        job = jobs[name]
        if job is not cross:
            assert job["runs-on"] == "ubuntu-26.04"
        steps = job["steps"]
        product = (
            "${{ matrix.workspace.product }}" if "workspace" in job["strategy"]["matrix"] else "${{ matrix.product }}"
        )
        if job is cross:
            product = "${{ matrix.crate.product }}"
        assert steps[-1]["env"]["PRODUCT"] == product
        scoped = [step for step in steps if "CI_PACKAGES" in step.get("env", {})]
        scopes = {
            "check-cross-os": "${{ matrix.crate.package }}",
            "check-gates": "${{ matrix.workspace.packages }}",
            "check-coverage": "${{ matrix.package }}",
            "crate": "${{ matrix.package }}",
        }
        assert scoped == ([steps[-1]] if name in scopes else [])
        assert steps[-1]["env"].get("CI_PACKAGES") == scopes.get(name)
        if groups:
            assert (
                steps[-1]["run"]
                == f'uv run --project ci --locked ci {SUITE_FEATURES[name]} suite --hosted --timings --root "projects/$PRODUCT" --groups {groups}'
            )
        assert any(
            step.get("run") == f"uv run --script tools/install.py --profile {profile} --no-build" for step in steps
        )
        (cache,) = [step["with"] for step in steps if step.get("uses", "").startswith("Swatinem/rust-cache@")]
        assert cache["add-job-id-key"] is False and cache["cache-bin"] is False
        assert cache["cache-workspace-crates"] is True
        assert cache["shared-key"] == "${{ runner.os }}-${{ runner.arch }}-" + key + product
        assert cache["workspaces"] == "projects/" + product + " -> ../../target" + (
            "/llvm-cov-target" if name == "check-coverage" else ""
        )
        writers = {
            "check-cross-os": "${{ matrix.crate.first }}",
            "crate": "${{ matrix.first }}",
            "check-coverage": "${{ matrix.first }}",
        }
        assert cache["save-if"] == writers.get(name, True)
        restore, save = [step for step in steps if step.get("uses", "").startswith("actions/cache/")]
        assert restore["with"] == save["with"]
        assert restore["with"]["key"].startswith("cargo-bin-" + profile + "-")
        assert "cache-hit" in save["if"]


def test_dylint_caches_are_scoped_to_check_dylint() -> None:
    def dylint_caches(name: str, job: str) -> list[dict]:
        steps = yaml.safe_load(read(DIRECTORY / name))["jobs"][job]["steps"]
        return [
            step
            for step in steps
            if step.get("uses", "").startswith(("actions/cache@", "actions/cache/restore@", "actions/cache/save@"))
            and str(step.get("with", {}).get("key", "")).startswith(("dylint-lib-", "dylint-target-"))
        ]

    check_steps = dylint_caches("check.yml", "check-architecture")
    assert len(check_steps) == 3
    assert dylint_caches("nightly.yml", "check") == []
    assert [step["uses"].split("@", 1)[0] for step in check_steps] == [
        "actions/cache",
        "actions/cache/restore",
        "actions/cache",
    ]
    assert [step.get("if") for step in check_steps] == [
        "matrix.product == fromJSON(needs.changes.outputs.architecture_products)[0]",
        "matrix.product != fromJSON(needs.changes.outputs.architecture_products)[0]",
        None,
    ]
    check_bin_saves = [
        step
        for step in yaml.safe_load(read(DIRECTORY / "check.yml"))["jobs"]["check-architecture"]["steps"]
        if step.get("uses", "").startswith("actions/cache/save@")
    ]
    assert len(check_bin_saves) == 1
    assert (
        check_bin_saves[0]["if"]
        == "matrix.product == fromJSON(needs.changes.outputs.architecture_products)[0] && steps.cargo_bin_cache.outputs.cache-hit != 'true'"
    )
    expected_lib = {
        "path": "~/.dylint_drivers\n~/.cargo/git/db\n~/.cargo/git/checkouts\ntarget/dylint/libraries\n",
        "key": "dylint-lib-${{ runner.os }}-${{ runner.arch }}-${{ hashFiles('tools/lints/rust-toolchain.toml') }}-${{ hashFiles('tools/lints/Cargo.lock', 'tools/lints/Cargo.toml', 'tools/lints/src/**', 'tools/lints/.cargo/config.toml', '.cargo/config.toml') }}",
        "restore-keys": "dylint-lib-${{ runner.os }}-${{ runner.arch }}-${{ hashFiles('tools/lints/rust-toolchain.toml') }}-\n",
    }
    expected_target_matrix = {
        "path": "~/.cargo/registry/index\n~/.cargo/registry/cache\ntarget/dylint/target\n",
        "key": "dylint-target-${{ runner.os }}-${{ runner.arch }}-${{ matrix.product }}-${{ hashFiles('tools/lints/rust-toolchain.toml') }}-${{ hashFiles(format('projects/{0}/Cargo.lock', matrix.product), 'tools/lints/Cargo.lock', 'tools/lints/Cargo.toml', 'tools/lints/src/**', '.cargo/config.toml') }}",
        "restore-keys": "dylint-target-${{ runner.os }}-${{ runner.arch }}-${{ matrix.product }}-${{ hashFiles('tools/lints/rust-toolchain.toml') }}-\n",
    }
    assert [step["with"] for step in check_steps] == [
        expected_lib,
        expected_lib,
        expected_target_matrix,
    ]


def test_cargo_config_omits_jemalloc_background_thread_on_macos_targets() -> None:
    env = tomllib.loads(read(ROOT / ".cargo/config.toml"))["env"]
    assert "background_thread:true" in env["JEMALLOC_SYS_WITH_MALLOC_CONF"]
    for key in (
        "AARCH64_APPLE_DARWIN_JEMALLOC_SYS_WITH_MALLOC_CONF",
        "X86_64_APPLE_DARWIN_JEMALLOC_SYS_WITH_MALLOC_CONF",
    ):
        assert key in env
        assert "background_thread" not in env[key]
        assert "narenas:4" in env[key]


def test_the_release_builds_every_target_in_one_matrix_whose_rows_run_the_same_steps() -> None:
    workflow = yaml.safe_load(read(DIRECTORY / "release.yml"))
    build = workflow["jobs"]["build"]
    assert build["strategy"]["fail-fast"] is False
    targets = [row["target"] for row in build["strategy"]["matrix"]["platform"]]
    assert targets == [
        "x86_64-unknown-linux-gnu",
        "aarch64-unknown-linux-gnu",
        "x86_64-unknown-linux-musl",
        "aarch64-unknown-linux-musl",
        "x86_64-apple-darwin",
        "aarch64-apple-darwin",
        "x86_64-pc-windows-msvc",
        "aarch64-pc-windows-msvc",
    ]
    packaged: dict[str, list[str]] = {}
    for package in sorted(ROOT.glob("projects/*/distribution/npm/platforms/*/package.json")):
        packaged.setdefault(package.parents[4].name, []).append(package.parent.name)
    assert set(packaged) == {"asymptote", "tastemaker"}
    wheels = [step for step in build["steps"] if step["uses"].startswith("PyO3/maturin-action@")]
    assert [(step["if"], step["with"]["working-directory"]) for step in wheels] == [
        (f"inputs.product == '{product}'", f"projects/{product}/distribution/pypi") for product in sorted(packaged)
    ]
    for action in ("setup-node", "download-artifact"):
        (step,) = [
            step
            for step in workflow["jobs"]["publish"]["steps"]
            if step.get("uses", "").startswith(f"actions/{action}@")
        ]
        assert step["if"] == "inputs.product != 'ryo' && inputs.product != 'instrumentation'"
    assert {product: sorted(names) for product, names in packaged.items()} == {
        product: sorted(targets) for product in packaged
    }


def test_ryo_ownership_contracts_and_bench_tool() -> None:
    ryo_root = ROOT / "projects/ryo"
    ryo_manifest = tomllib.loads(read(ryo_root / "Cargo.toml"))
    tools = tomllib.loads(read(ryo_root / "asymptote.toml"))["tools"]
    by_id = {tool["id"]: tool for tool in tools}
    assert "check" in by_id["test-benches"]["groups"]
    assert "check" in by_id["test-operators-doc"]["groups"]
    listing = by_id["test-operators-doc"]["run"][-1]
    assert "set -euo pipefail" in listing
    assert "cargo test --locked --all-features --doc -p idiomatic-sh-ryo-operators -- --list" in listing
    assert "grep -Eq ': test$'" in listing
    check_32bit = by_id["check-32bit"]
    assert check_32bit["groups"] == ["32bit"]
    check_32bit_cmd = " ".join(check_32bit["run"])
    for flag in ("set -euo pipefail", "--target wasm32-unknown-unknown", "--locked", "--all-features", "--lib"):
        assert flag in check_32bit_cmd
    checked_32bit_packages = set(re.findall(r"(?:^|\s)-p\s+([\w-]+)", check_32bit_cmd))
    kernel_packages = {
        tomllib.loads(read(manifest))["package"]["name"]
        for manifest in sorted((ryo_root / "crates/kernel").glob("**/Cargo.toml"))
    }
    assert checked_32bit_packages == kernel_packages
    cpu_tool = by_id["cpu-instructions"]
    assert cpu_tool["groups"] == ["cpu-instructions"]
    assert cpu_tool["output"] == "bmf"
    assert cpu_tool["run"] == [
        "cargo",
        "run",
        "--locked",
        "-p",
        "idiomatic-sh-ryo-replay",
        "--bin",
        "ryo-replay",
        "--",
        "callgrind",
    ]
    assert cpu_tool["tolerance-percent"] == {"instructions": 2, "l1-misses": 5, "ll-misses": 5, "estimated-cycles": 2}
    assert by_id["bench"]["run"] == [
        "bash",
        "-c",
        'set -euo pipefail; cargo fetch --locked; cp Cargo.lock ../../tools/perf/e2e-gate/runner/Cargo.lock; cargo fetch --manifest-path ../../tools/perf/e2e-gate/runner/Cargo.toml; cargo run --release --offline --manifest-path ../../tools/perf/e2e-gate/runner/Cargo.toml --features jemalloc --target-dir "${CARGO_TARGET_DIR:-../../target}" -- gate --nightly --report-dir ../../target/benchmark/e2e-gate',
    ]
    assert by_id["bench"]["groups"] == ["benchmarks"]
    assert by_id["check-e2e-gate"]["run"] == [
        "bash",
        "-c",
        'set -euo pipefail; cargo fetch --locked; cp Cargo.lock ../../tools/perf/e2e-gate/runner/Cargo.lock; cargo fetch --manifest-path ../../tools/perf/e2e-gate/runner/Cargo.toml; cargo test --manifest-path ../../tools/perf/e2e-gate/runner/Cargo.toml --all-targets --offline --target-dir "${CARGO_TARGET_DIR:-../../target}"',
    ]
    assert "target" not in by_id["check-e2e-gate"]
    assert {"pr", "pr-perf", "pr-perf-main", "check"} <= set(by_id["check-e2e-gate"]["groups"])
    assert {"pr", "pr-perf", "pr-perf-main", "benchmarks"} <= set(by_id["torture-and-edge-gate"]["groups"])
    assert {"pr", "pr-perf", "pr-perf-main", "benchmarks"} <= set(by_id["e2e-bmf-ratchet"]["groups"])
    assert by_id["e2e-bmf-ratchet"]["output"] == "bmf"
    assert by_id["e2e-bmf-ratchet"]["tolerance-percent"] == {
        "nodes_visited": 2,
        "anchor_dispatches": 2,
        "dispatches_per_1k_nodes": 2,
        "matcher_calls": 2,
        "dag_steps": 2,
        "alloc_count": 3,
        "alloc_bytes": 3,
        "alloc_bytes_per_source_byte": 3,
        "allocs_per_kb": 3,
    }
    # Every single one of the 32 workspace members in projects/ryo/Cargo.toml gets pure-Rust colocated per-crate tools
    # (`<crate>/clippy`, `<crate>/test`, `<crate>/doc`), and all 21 replay-enabled `crates/*` packages also get `<crate>/replay`.
    # Zero bucketing (`test-core`, `test-cli`, `test-language/*`) and zero Python wrappers (`test-main`, `test-affected`).
    retired_buckets = (
        "test-core",
        "test-cli",
        "test-main",
        "test-affected",
        "test-manifest",
        "test-kernel",
        "test-language-interface",
        "test-engine",
        "test-workflows",
        "test-sdk",
        "component-replays",
        "replay-audit",
        "cargo-clippy-pr",
        "clippy-benches",
    )
    for retired in retired_buckets:
        assert retired not in by_id, retired
    assert not any(tid.startswith("test-language/") for tid in by_id)

    ws_members = {}
    for rel in ryo_manifest["workspace"]["members"]:
        member_dir = (ryo_root / rel).resolve()
        pkg_name = tomllib.loads(read(member_dir / "Cargo.toml"))["package"]["name"]
        ws_members[pkg_name] = (rel, member_dir.is_relative_to((ryo_root / "crates").resolve()))

    declared_ryo_crates = manifest_factory.new(ROOT).crates("ryo")
    assert len(declared_ryo_crates) == len(ws_members) == 32
    assert {pkg for _, pkg in declared_ryo_crates} == set(ws_members)
    # Direct-tree language provider adapters are verified by per-crate unit/doc tests plus e2e-gate/torture/bmf-ratchet
    # rather than standalone `benches/performance.rs` replay targets; core kernel/engine/query/sdk crates keep `<crate>/replay`.
    no_replay_product_crates = {
        "idiomatic-sh-ryo-table",
        "idiomatic-sh-ryo-relations",
        "idiomatic-sh-ryo-parser",
        "idiomatic-sh-ryo-parser-elixir",
        "idiomatic-sh-ryo-parser-go",
        "idiomatic-sh-ryo-parser-haskell",
        "idiomatic-sh-ryo-parser-json",
        "idiomatic-sh-ryo-parser-yaml",
        "idiomatic-sh-ryo-bash",
        "idiomatic-sh-ryo-css",
        "idiomatic-sh-ryo-elixir",
        "idiomatic-sh-ryo-go",
        "idiomatic-sh-ryo-haskell",
        "idiomatic-sh-ryo-html",
        "idiomatic-sh-ryo-json",
        "idiomatic-sh-ryo-markdown",
        "idiomatic-sh-ryo-python",
        "idiomatic-sh-ryo-rust",
        "idiomatic-sh-ryo-sql",
        "idiomatic-sh-ryo-toml",
        "idiomatic-sh-ryo-typescript",
        "idiomatic-sh-ryo-yaml",
    }
    replay_count = 0
    for short, pkg in declared_ryo_crates:
        rel, is_product_crate = ws_members[pkg]
        expected_target = f"{rel}/**"
        clippy_tool = by_id[f"{short}/clippy"]
        assert clippy_tool["run"] == [
            "cargo",
            "clippy",
            "--locked",
            "--all-features",
            "--no-deps",
            "--all-targets",
            "-p",
            pkg,
        ]
        assert clippy_tool["target"] == expected_target
        assert {f"crate/{short}", "crate-clippy", "pr", "pr-clippy"} <= set(clippy_tool["groups"])
        test_tool = by_id[f"{short}/test"]
        assert test_tool["run"] == [
            "cargo",
            "nextest",
            "run",
            "--locked",
            "--all-features",
            "--no-tests=fail",
            "-p",
            pkg,
        ]
        assert test_tool["target"] == expected_target
        assert {f"crate/{short}", "crate-test", "check", "pr", "pr-test"} <= set(test_tool["groups"])
        doc_tool = by_id[f"{short}/doc"]
        assert doc_tool["run"] == ["cargo", "test", "--locked", "--all-features", "--doc", "-p", pkg]
        assert doc_tool["target"] == expected_target
        assert {f"crate/{short}", "crate-doc", "check", "pr", "pr-test"} <= set(doc_tool["groups"])
        if is_product_crate and pkg not in no_replay_product_crates:
            replay_count += 1
            replay_tool = by_id[f"{short}/replay"]
            assert replay_tool["run"] == [
                "cargo",
                "run",
                "--locked",
                "-p",
                "idiomatic-sh-ryo-replay",
                "--bin",
                "ryo-replay",
                "--",
                "verify",
                "--package",
                pkg,
            ]
            assert replay_tool["target"] == expected_target
            assert {f"crate/{short}", "crate-replay", "check", "pr"} <= set(replay_tool["groups"])
        else:
            assert f"{short}/replay" not in by_id
    assert replay_count == 7

    # Operator baseline lives in `crate/operators`; engine DHAT keeps its lockfile id `memory-allocation` in `crate/engine`.
    assert by_id["operator-baseline"]["run"] == [
        "cargo",
        "run",
        "--locked",
        "-p",
        "idiomatic-sh-ryo-replay",
        "--bin",
        "ryo-replay",
        "--",
        "baseline",
    ]
    assert {"crate/operators", "check", "pr"} <= set(by_id["operator-baseline"]["groups"])
    assert {"crate/engine", "memory", "pr"} <= set(by_id["memory-allocation"]["groups"])
    assert {"pr-perf-main", "benchmarks"} <= set(by_id["component-timings"]["groups"])
    assert by_id["component-timings"]["run"] == [
        "uv",
        "run",
        "--project",
        "../../ci",
        "--locked",
        "ci",
        "performance",
        "timings",
    ]

    retired_side_checks = {
        "port-contracts",
        "collection-contracts",
        "boundary-tests",
        "boundary-consumer",
        "boundary-consumer-all-features",
        "boundary-signatures",
        "boundary-signatures-all-features",
    }
    for product in PRODUCTS:
        product_tools = {t["id"]: t for t in tomllib.loads(read(ROOT / f"projects/{product}/asymptote.toml"))["tools"]}
        assert "cargo-machete" not in product_tools, product
        assert retired_side_checks.isdisjoint(product_tools), product
        assert "test-core" not in product_tools and "test-cli" not in product_tools, product
        assert "test-main" not in product_tools and "test-affected" not in product_tools, product
        assert [tid for tid, t in product_tools.items() if "clippy" in t["groups"]] == ["cargo-clippy"], product
        for tid, tool in product_tools.items():
            crate_groups = [g for g in tool["groups"] if g.startswith("crate/")]
            assert len(crate_groups) <= 1, (product, tid, crate_groups)
            in_pr_subgroups = bool(set(tool["groups"]) & {"lint", "pr-clippy", "pr-perf"}) or bool(crate_groups)
            assert ("pr" in tool["groups"]) == in_pr_subgroups, (product, tid)
            if "lint" in tool["groups"]:
                assert "target" not in tool, (product, tid)
    for small in ("tastemaker", "asymptote"):
        small_root = ROOT / f"projects/{small}"
        small_meta = json.loads(
            subprocess.run(
                ["cargo", "metadata", "--no-deps", "--locked", "--format-version", "1"],
                cwd=small_root,
                capture_output=True,
                text=True,
                check=True,
            ).stdout
        )
        testable_pkgs = {
            pkg["name"]
            for pkg in small_meta["packages"]
            if any(t.get("test") and "bench" not in t.get("kind", []) for t in pkg.get("targets", []))
        }
        declared_small = manifest_factory.new(ROOT).crates(small)
        assert {pkg for _, pkg in declared_small} == testable_pkgs, (small, declared_small, testable_pkgs)
        small_tools = {t["id"]: t for t in tomllib.loads(read(small_root / "asymptote.toml"))["tools"]}
        for short, pkg in declared_small:
            tool = small_tools[f"{short}/test"]
            assert tool["run"] == [
                "cargo",
                "nextest",
                "run",
                "--locked",
                "--all-features",
                "--no-tests=fail",
                "-p",
                pkg,
            ]
            assert {f"crate/{short}", "crate-test", "check", "pr", "pr-test"} <= set(tool["groups"])
            clippy = small_tools[f"{short}/clippy"]
            assert clippy["run"] == [
                "cargo",
                "clippy",
                "--locked",
                "--all-features",
                "--no-deps",
                "--all-targets",
                "-p",
                pkg,
            ]
            assert clippy["target"] == tool["target"]
            assert {f"crate/{short}", "crate-clippy", "pr", "pr-clippy"} <= set(clippy["groups"])
    asy_tools = {t["id"]: t for t in tomllib.loads(read(ROOT / "projects/asymptote/asymptote.toml"))["tools"]}
    assert {"crate/core", "memory", "pr", "pr-test"} <= set(asy_tools["memory-allocation"]["groups"])


def test_pr_bench_clippy_selects_every_tracked_benchmark() -> None:
    """Check benchmark target selection for tastemaker with the same Git pathspec semantics as Asymptote."""
    root = ROOT / "projects/tastemaker"
    tools = tomllib.loads(read(root / "asymptote.toml"))["tools"]
    targets = [tool["target"] for tool in tools if "crate-clippy" in tool["groups"] and "--all-targets" in tool["run"]]

    def tracked(*globs: str) -> set[str]:
        command = ["git", "ls-files", "--", *(f":(glob){glob}" for glob in globs)]
        return set(subprocess.run(command, cwd=root, check=True, capture_output=True, text=True).stdout.splitlines())

    benches = tracked("**/benches/**")
    assert benches
    assert benches <= tracked(*targets)


def test_every_asymptote_target_glob_is_valid_git_pathspec_matching_tracked_files() -> None:
    """Asymptote 0.2.0 evaluates `target` via Git `:(glob)` wildmatch, which does NOT expand `{a,b}` brace alternation."""
    for manifest in [ROOT / "asymptote.toml", *sorted(ROOT.glob("projects/*/asymptote.toml"))]:
        for tool in tomllib.loads(read(manifest))["tools"]:
            target = tool.get("target")
            if target is None:
                continue
            assert "{" not in target and "}" not in target, (
                f"{manifest}:{tool['id']} uses unsupported brace alternation in Git glob: {target}"
            )
            matched = subprocess.run(
                ["git", "ls-files", "--", f":(glob){target}"],
                cwd=manifest.parent,
                check=True,
                capture_output=True,
                text=True,
            ).stdout.strip()
            assert matched, f"{manifest}:{tool['id']} target `:(glob){target}` matches zero tracked files"


def test_every_job_using_full_profile_sets_up_node_first() -> None:
    """Any workflow job running `--profile full` installs NODE_TOOLS via npm and must set up Node.js first."""
    for path in WORKFLOWS:
        workflow = yaml.safe_load(read(path))
        for name, defined in workflow["jobs"].items():
            steps = defined.get("steps", [])
            has_full = any(
                "--profile full" in step.get("run", "") or step.get("run") == NIGHTLY_INSTALL for step in steps
            )
            if has_full:
                assert any(step.get("uses", "").startswith("actions/setup-node@") for step in steps), (
                    f"{path.name}:{name}"
                )


def test_instrumentation_package_nightly_build_is_strictly_outside_pr_groups() -> None:
    """`isolated.py --allow-nightly-build` runs nightly (cargo-public-api 0.52.0 ships no Linux prebuilt); PR groups never invoke it."""
    root_tools = {t["id"]: t for t in tomllib.loads(read(ROOT / "asymptote.toml"))["tools"]}
    pkg = root_tools["instrumentation-package"]
    assert pkg["groups"] == ["tool-audit"]
    assert "--allow-nightly-build" in pkg["run"]


def test_workflows_never_change_the_asymptote_baseline() -> None:
    for path in WORKFLOWS:
        assert not re.search(r"\basymptote (up|down)\b", read(path))


def test_no_tool_a_pull_request_runs_holds_a_time() -> None:
    for path in [ROOT / "asymptote.toml", *sorted(ROOT.glob("projects/*/asymptote.toml"))]:
        for tool in tomllib.loads(read(path))["tools"]:
            if set(tool["groups"]) & {"pr", "pr-perf", "memory", "repository", "repository-check", "pull-request"}:
                timed = [m for m in tool.get("tolerance-percent", {}) if re.search(r"-m?s$", m)]
                assert not timed, f"{path}: {tool['id']} holds a wall time {timed} in PR/memory groups"


def test_every_crate_with_allocations_harness_has_a_deterministic_bmf_tool() -> None:
    """Every crate with a DHAT `allocations` test harness must have a deterministic BMF lock tool in `asymptote.toml`."""
    discovered = 0
    for product in PRODUCTS:
        product_root = ROOT / "projects" / product
        workspace = tomllib.loads(read(product_root / "Cargo.toml"))
        tools = tomllib.loads(read(product_root / "asymptote.toml"))["tools"]
        crates_by_pkg = {pkg: short for short, pkg in manifest_factory.new(ROOT).crates(product)}
        for member_rel in workspace["workspace"]["members"]:
            member_dir = (product_root / member_rel).resolve()
            has_harness = (member_dir / "tests/allocations.rs").is_file() or (
                member_dir / "tests/allocations/main.rs"
            ).is_file()
            if not has_harness:
                continue
            discovered += 1
            pkg = tomllib.loads(read(member_dir / "Cargo.toml"))["package"]["name"]
            short = crates_by_pkg[pkg]
            matching = [
                tool
                for tool in tools
                if tool.get("output") == "bmf"
                and "--test allocations" in " ".join(tool["run"])
                and (f"--package {pkg}" in " ".join(tool["run"]) or f"-p {pkg}" in " ".join(tool["run"]))
            ]
            assert len(matching) == 1, (product, pkg, [t["id"] for t in matching])
            tool = matching[0]
            assert set(tool.get("tolerance-percent", {})) == {"max-bytes", "total-blocks"}, (product, tool["id"])
            if product == "ryo":
                assert f"crate/{short}" in tool["groups"] and "pr" in tool["groups"], (product, tool["id"])
    assert discovered >= 9, f"expected at least 9 crates with DHAT allocations harnesses, found {discovered}"


MOLD = "rui314/setup-mold@"
BUILDS_RUST = re.compile(
    r"(^|\s)(rustup toolchain install|cargo |uv run --script tools/install\.py --profile (pr-rust|pr-dylint|full)\b)"
)
LINT_ONLY_CHECK = re.compile(r"\bsuite --hosted\b.*\s--groups lint(\s|$)")


def unlinked_problems(workflow: dict) -> list[str]:
    """A Linux job outside a container that builds Rust sets up mold first."""
    found = []
    for name, each in (workflow.get("jobs") or {}).items():
        if each.get("container") or not str(each.get("runs-on", "")).startswith("ubuntu"):
            continue
        steps = each.get("steps", [])
        if any(LINT_ONLY_CHECK.search(str(step.get("run", ""))) for step in steps) and not any(
            re.search(
                r"(^|\s)(cargo |uv run --script tools/install\.py --profile (pr-rust|full)\b)", str(step.get("run", ""))
            )
            for step in steps
        ):
            continue
        mold = False
        for step in steps:
            mold = mold or str(step.get("uses", "")).startswith(MOLD)
            if BUILDS_RUST.search(str(step.get("run", ""))) and not mold:
                found.append(f"{name}: builds Rust before setting up mold")
                break
    return found


@pytest.mark.parametrize("path", WORKFLOWS, ids=lambda path: path.name)
def test_every_linux_job_that_builds_rust_sets_up_mold_first(path: Path) -> None:
    assert unlinked_problems(yaml.safe_load(read(path))) == []


def test_a_linux_job_that_builds_rust_without_mold_is_refused() -> None:
    bare = {"jobs": {"check": {"runs-on": "ubuntu-26.04", "steps": [{"run": "rustup toolchain install"}]}}}
    linked = {
        "jobs": {
            "check": {"runs-on": "ubuntu-26.04", "steps": [{"uses": MOLD + "x"}, {"run": "rustup toolchain install"}]}
        }
    }
    lint_only = {
        "jobs": {
            "check-lint": {
                "runs-on": "ubuntu-26.04",
                "steps": [
                    {"run": "rustup toolchain install"},
                    {"run": "uv run --script tools/install.py --profile pr-lint --no-build"},
                    {
                        "run": 'uv run --project ci --locked ci lint_architecture suite --hosted --timings --root "projects/$PRODUCT" --groups lint'
                    },
                ],
            }
        }
    }
    assert unlinked_problems(bare) == ["check: builds Rust before setting up mold"]
    assert unlinked_problems(linked) == []
    assert unlinked_problems(lint_only) == []


def test_documented_ryo_checks_are_selectable() -> None:
    """The documented focused and stacked PR commands must select declared tools and groups."""
    plan = read(ROOT / "tools/perf/e2e-gate/PLAN.md")
    _, heading, section = plan.partition("## Local checks for each crate\n")
    assert heading, "Missing local Ryo check instructions in PLAN.md"
    instructions = section.split("\n## ", 1)[0]
    assert "From `projects/ryo`" in instructions
    examples = "\n".join(re.findall(r"asymptote check [^`\n]+", instructions))
    tools = set(re.findall(r"--tool(?:=| )(\S+)", examples))
    groups = {group for names in re.findall(r"--groups(?:=| )(\S+)", examples) for group in names.split(",")}
    declared = tomllib.loads((ROOT / "projects/ryo/asymptote.toml").read_text())["tools"]
    assert "tastemaker" in tools
    assert {"no-compile", "pr-clippy", "pr-test", "pr"} <= groups
    assert tools <= {tool["id"] for tool in declared}
    assert groups <= {group for tool in declared for group in tool["groups"]}


def test_ryo_no_compile_group_covers_lint_and_keeps_the_pr_gate_intact() -> None:
    """The local migration loop must include TM and leave compiler-backed work for the second pass."""
    tools = tomllib.loads(read(ROOT / "projects/ryo/asymptote.toml"))["tools"]

    def members(*groups: str) -> set[str]:
        return {tool["id"] for tool in tools if set(groups).intersection(tool["groups"])}

    fast = members("no-compile")
    crate_groups = {group for tool in tools for group in tool["groups"] if group.startswith("crate/")}
    later = members("pr-perf", *crate_groups)
    assert fast == {"cargo-fmt", "tastemaker", "cargo-deny"}
    assert fast == members("lint")
    assert fast.isdisjoint(later)
    assert fast | later == members("pr")


@pytest.mark.parametrize("product", PRODUCTS)
def test_upfront_groups_prove_each_platform_and_partition_linux_without_duplicates(product: str) -> None:
    tools = tomllib.loads(read(ROOT / f"projects/{product}/asymptote.toml"))["tools"]

    def members(*groups: str) -> set[str]:
        return {tool["id"] for tool in tools if set(groups).intersection(tool["groups"])}

    smoke = set() if product == "ryo" else {"smoke"}
    assert members("workspace-tests") == {"test-default"} | smoke
    assert members("default-tests") == {"test-default"}
    assert members("smoke") == smoke
    for group in ("test-benches", "test-bdd", "test-default"):
        assert members(group) == {group}
    assert members("clippy") == {"cargo-clippy"}
    assert members("cross-os") == {"test-default", "test-bdd"}
    by_id = {tool["id"]: tool for tool in tools}
    assert by_id["check-all-targets"]["groups"] == ["check"]
    for check in members("cross-os") | {"check-all-targets"}:
        assert by_id[check]["run"] == [
            "uv",
            "run",
            "--project",
            "../../ci",
            "--locked",
            "ci",
            *SCOPE_COMMANDS[check].split(),
        ]
    assert by_id["test-benches"]["run"] == [
        "uv",
        "run",
        "--project",
        "../../ci",
        "--locked",
        "ci",
        "performance",
        "benches",
    ]
    assert members("msrv") == {"cargo-msrv"}
    assert members("coverage") == {"coverage"}
    assert members("hack") == {"cargo-hack"}
    assert members("resolution") == {"fresh-resolution"}
    assert members("clippy-all") == {"cargo-clippy-default"}
    assert by_id["test-doc"]["run"] == ["cargo", "test", "--workspace", "--locked", "--all-features", "--doc"]
    if product == "ryo":
        assert by_id["test-doc"]["groups"] == ["test-doc"]  # PRs run each <crate>/doc on its shard.
    expected_linux = (
        {"cargo-doc", "test-operators-doc", "check-instrumentation"} if product == "ryo" else {"cargo-doc", "test-doc"}
    )
    assert members("linux-check") == expected_linux
    for tool, command in [("coverage", "coverage"), ("cargo-hack", "hack")]:
        assert by_id[tool]["run"] == [
            "uv",
            "run",
            "--project",
            "../../ci",
            "--locked",
            "ci",
            *SCOPE_COMMANDS[command].split(),
        ]
    assert members("dylint") == {"cargo-dylint"}
    assert bool(members("pr-perf")) == bool(members("pr-perf-main")) == (product in PERF_PRODUCTS)
    gate = changes_composition.build_changes()
    plan = gate.run(ChangesRequest("workflow_dispatch", product))
    (row,) = gate.workspace_rows(plan)
    assert row["product"] == product
    assert row["packages"] == ""
    msrv = tomllib.loads(read(ROOT / "projects" / product / "Cargo.toml"))["workspace"]["package"]["rust-version"]
    assert gate.msrv_rows(plan) == [{"product": product, "msrv": msrv}]
    for perf in ("pr-perf", "pr-perf-main"):
        buckets = [
            members("lint"),
            members("dylint"),
            members("coverage"),
            members("msrv"),
            members("clippy", "clippy-all", "hack", "resolution"),
            members("test-benches", "test-bdd"),
        ]
        buckets.extend(
            members(selector(Suite(".", test["suite"], False, False, False, None)))
            for test in gate.release_test_rows(plan)
        )
        buckets.extend(members(*shard["groups"].split(",")) for shard in plan.shards())
        if plan.perf_products:
            buckets.append(members(perf))
        seen = set()
        for bucket in buckets:
            assert bucket and seen.isdisjoint(bucket), (product, seen & bucket)
            seen |= bucket
        expected = members("lint", "check", "clippy", "memory", "python-release")
        expected |= members("dylint", "coverage", "msrv", "clippy-all", "hack", "resolution", "workspace-tests")
        assert len(expected) == (98 if product == "ryo" else 21)
        assert seen & members("cross-os") == {"test-bdd"}
        # Default-feature Nextest compiles all targets on each platform in one pass.
        assert seen | members("cross-os") == (expected - {"check-all-targets"}) | members(perf, "crate-clippy"), product


def test_linux_runs_memory_even_when_the_owning_crate_is_unaffected() -> None:
    plan = changed("projects/ryo/crates/edges/sdk/src/lib.rs")
    assert changes_composition.build_changes().release_test_rows(plan) == [
        {"product": "ryo", "suite": suite} for suite in ("documentation", "memory", "python-release")
    ]


@pytest.mark.parametrize("product", PRODUCTS)
def test_file_builds_crate_graph_matches_cargo_metadata(product: str, monkeypatch) -> None:
    """Pure-Python `FileBuilds.crate_graph` must match `cargo metadata` reverse-dependency edges identically."""
    # The root profile runs these tests without build tools. Resolving dependencies probes rustc.
    monkeypatch.setenv("RUSTC_WRAPPER", "")
    ws_root = ROOT / "projects" / product
    meta = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--locked", "--all-features", "--format-version", "1"],
            cwd=ws_root,
            capture_output=True,
            text=True,
            check=True,
        ).stdout
    )
    member_ids = set(meta["workspace_members"])
    id_to_name = {pkg["id"]: pkg["name"] for pkg in meta["packages"] if pkg["id"] in member_ids}
    local_ids = {pkg["id"] for pkg in meta["packages"] if pkg["id"] in member_ids or pkg.get("source") is None}
    adj: dict[str, set[str]] = {pid: set() for pid in local_ids}
    for node in meta["resolve"]["nodes"]:
        pid = node["id"]
        if pid not in local_ids:
            continue
        for dep in node.get("dependencies", []):
            if dep in local_ids:
                adj[dep].add(pid)
    expected: dict[str, set[str]] = {name: set() for name in id_to_name.values()}
    for mid, mname in id_to_name.items():
        seen = {mid}
        stack = [mid]
        while stack:
            cur = stack.pop()
            for nxt in adj.get(cur, ()):
                if nxt not in seen:
                    seen.add(nxt)
                    stack.append(nxt)
                    if nxt in id_to_name:
                        expected[mname].add(id_to_name[nxt])
    graph = builds_factory.new(ROOT).crate_graph(product)
    assert set(graph.members) == set(id_to_name.values())
    for name in id_to_name.values():
        seen = {name}
        stack = [name]
        while stack:
            cur = stack.pop()
            for nxt in graph.rdeps.get(cur, ()):
                if nxt not in seen:
                    seen.add(nxt)
                    stack.append(nxt)
        assert seen - {name} == expected[name], (product, name)


def test_check_caches_have_one_writer_per_key_and_no_automatic_uv_saves():
    assert "refs/heads/main" not in read(DIRECTORY / "check.yml")
    jobs = yaml.safe_load(read(DIRECTORY / "check.yml"))["jobs"]
    for name, job in jobs.items():
        for step in job["steps"]:
            if step.get("uses", "").startswith("astral-sh/setup-uv@"):
                assert step["with"]["enable-cache"] is False, name
            if not step.get("uses", "").startswith("actions/cache/save@"):
                continue
            key = step["with"]["key"]
            assert "cache-hit" in step["if"]
            if name == "check-cross-os":
                assert all(field in key for field in ("matrix.crate.product", "runner.os", "runner.arch"))
                assert step["if"] == "matrix.crate.first && steps.cargo_bin_cache.outputs.cache-hit != 'true'"
            elif name in {"crate", "check-coverage", "check-gates", "check-tests"}:
                assert step["if"] == "strategy.job-index == 0 && steps.cargo_bin_cache.outputs.cache-hit != 'true'"
            elif "strategy" in job:
                matrix = job["strategy"]["matrix"]
                rows = matrix.get("product", matrix.get("include"))
                first = rows.removeprefix("${{ ").removesuffix(" }}") + "[0]"
                if "include" in matrix:
                    first += ".product"
                assert f"matrix.product == {first}" in step["if"], name
