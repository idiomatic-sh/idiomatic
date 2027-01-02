import pytest

from ci.core.changed_scope.domain.changes import service
from ci.core.changed_scope.domain.changes.types import CrateTarget


@pytest.mark.parametrize(
    "path",
    [
        "README.md",
        ".agents/skills/example/SKILL.md",
        ".vale.ini",
        ".vale/styles/Idiomatic/words.yml",
        "tastemaker.lock",
        "ci/src/ci/core/release/application/service.py",
        "ci/src/ci/cli/release/command.py",
        "ci/src/ci/core/changed_scope/domain/changes/service_test.py",
        "ci/cli_test.py",
        "ci/tests/data/example.json",
        "ci/tastemaker/specs/workspace/0.1.0/spec.toml",
        "ci/tastemaker.toml",
        "ci/tastemaker.lock",
        "tastemaker/specs/ci/0.3.12/CHANGELOG.md",
        "tastemaker/benchmarks/rules/example/CHANGELOG.md",
        ".github/workflows/nightly.yml",
        ".github/workflows/release.yml",
    ],
)
def test_repository_checks_cover_root_inputs(path):
    assert service.classify(path) == (service.Scope.ROOT, None)


@pytest.mark.parametrize(
    "path",
    [
        "tastemaker/rules/example/rule.toml",
        "tastemaker/specs/ci/spec.toml",
        "tastemaker/templates/example/template.toml",
    ],
)
def test_shared_definitions_require_architecture(path):
    assert service.classify(path) == (service.Scope.ARCHITECTURE, None)


@pytest.mark.parametrize(
    "path",
    [
        "ci/src/ci/kernel/products/domain/types.py",
        "ci/src/ci/core/release_tools/command.py",
        "ci/src/ci/cli/changed_scope/command.py",
        "tastemaker.toml",
        "asymptote.toml",
        "ci/pyproject.toml",
        "ci/uv.lock",
        ".github/actionlint.yaml",
        ".github/scripts/sccache-gha.js",
        ".github/workflows/check.yml",
    ],
)
def test_harness_requires_canaries(path):
    assert service.classify(path) == (service.Scope.CANARY, None)


@pytest.mark.parametrize(
    "path",
    [
        "tools/install.py",
        "tools/perf/e2e-gate-extra/main.rs",
        ".cargo/config.toml",
        "rust-toolchain.toml",
        "clippy.toml",
        "rustfmt.toml",
    ],
)
def test_compiler_and_build_inputs_require_every_crate(path):
    assert service.classify(path) == (service.Scope.FULL, None)


def test_product_ownership_is_independent_of_shared_checks():
    assert service.classify("tastemaker/benchmarks/package.toml") == (service.Scope.ROOT, "tastemaker")
    for path in (
        "projects/ryo/cli/src/main.rs",
        "tools/perf/e2e-gate/runner/src/main.rs",
        "tools/perf/instrumentation/interface/src/lib.rs",
        "tools/perf/runners/replay/src/lib.rs",
    ):
        assert service.classify(path) == (service.Scope.ROOT, "ryo")


def test_canary_checks_do_not_grant_workspace_verification():
    canary = CrateTarget("ryo", "table")
    plan = service.plan_checks({service.Scope.CANARY}, (), (), (canary,), set(), frozenset(), frozenset())
    assert plan.products == plan.affected_crates == ()
    assert plan.crates == (canary,)
    assert plan.skips == ("coverage", "gates", "tests", "msrv", "performance")


def test_dependency_closure_terminates_on_cycles():
    assert service._reverse_closure({"a"}, {"a": frozenset({"b"}), "b": frozenset({"a"})}) == {"a", "b"}
