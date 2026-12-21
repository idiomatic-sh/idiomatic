"""What the file adapter of `manifest` promises beside the port's contract, proven
without running the tool it wraps."""

from __future__ import annotations

from ci.core.changed_scope.outbound.manifest.adapters.file import (
    factory as manifest_factory,
)
from ci.core.changed_scope.outbound.manifest.fixtures import contract


def test_a_product_names_the_products_its_tool_targets_reach(tmp_path) -> None:
    manifest = tmp_path / "projects" / "asymptote" / "asymptote.toml"
    manifest.parent.mkdir(parents=True)
    manifest.write_text(
        '[[tools]]\nid = "test-cli"\ngroups = ["check"]\ntarget = "../tastemaker/**"\n\n'
        '[[tools]]\nid = "bench"\ngroups = ["bench"]\ntarget = "../ryo/crates/**"\n\n'
        '[[tools]]\nid = "fmt"\ngroups = ["lint"]\n'
    )
    contract.check(manifest_factory.new(tmp_path), "asymptote", frozenset({"tastemaker", "ryo"}))


def test_a_product_whose_targets_stay_home_names_none(tmp_path) -> None:
    manifest = tmp_path / "projects" / "ryo" / "asymptote.toml"
    manifest.parent.mkdir(parents=True)
    manifest.write_text('[[tools]]\nid = "fmt"\ngroups = ["lint"]\ntarget = "crates/**"\n')
    assert manifest_factory.new(tmp_path).named("ryo") == frozenset()


def test_a_product_targeting_a_repo_tool_outside_projects_names_no_other_product(tmp_path) -> None:
    manifest = tmp_path / "projects" / "ryo" / "asymptote.toml"
    manifest.parent.mkdir(parents=True)
    manifest.write_text(
        '[[tools]]\nid = "check-e2e-gate"\ngroups = ["pr", "pr-test"]\ntarget = "../../tools/perf/e2e-gate/**"\n'
    )
    assert manifest_factory.new(tmp_path).named("ryo") == frozenset()


def test_crates_and_lock_crates_are_read_from_asymptote_manifest(tmp_path) -> None:
    manifest = tmp_path / "projects" / "ryo" / "asymptote.toml"
    manifest.parent.mkdir(parents=True)
    manifest.write_text(
        '[[tools]]\nid = "table/test"\ngroups = ["crate/table", "crate-test", "pr"]\n'
        'run = ["cargo", "nextest", "run", "--locked", "-p", "idiomatic-sh-ryo-table"]\n\n'
        '[[tools]]\nid = "engine/test"\ngroups = ["crate/engine", "crate-test", "pr"]\n'
        'run = ["cargo", "nextest", "run", "--locked", "-p", "idiomatic-sh-ryo-engine"]\n\n'
        '[[tools]]\nid = "memory-allocation"\ngroups = ["crate/engine", "memory", "pr"]\noutput = "bmf"\n'
        'run = ["bash", "-c", "true"]\n'
    )
    adapter = manifest_factory.new(tmp_path)
    assert adapter.crates("ryo") == (("table", "idiomatic-sh-ryo-table"), ("engine", "idiomatic-sh-ryo-engine"))
    assert adapter.lock_crates("ryo") == frozenset({"engine"})
