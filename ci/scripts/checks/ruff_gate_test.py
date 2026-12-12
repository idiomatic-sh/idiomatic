"""Regression tests for the full-pack performance workload and its oracle."""

import importlib.util
import json
from collections import Counter
from hashlib import sha256
from pathlib import Path

import pytest
import tomllib

ROOT = Path(__file__).resolve().parents[3]
GATE = ROOT / "tools/perf/e2e-gate"


def load(name):
    spec = importlib.util.spec_from_file_location(name, GATE / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_archived_selection_and_observers_cannot_shrink_workload(tmp_path):
    gate = load("e2e-gate")
    pack = (
        ROOT / "projects/ryo/crates/languages/adapters/python/benchmarks/linters/ruff"
    )
    archive = tmp_path / "original.json"
    config = {
        "parser_configuration": "python-target=3.10",
        "rule_context": {"tables": {}},
    }
    original = dict(
        config,
        selected_rules=["RUF100"],
        rule_observations={"RUF100": []},
        query_modules={},
        rule_applicability={},
    )
    archive.write_text(json.dumps(original))
    work = tmp_path / "work"
    work.mkdir()
    cfg = {
        "mode": "python",
        "repo_rel": ".",
        "request_rel": archive.name,
        "use_python_pack": True,
    }
    args, _ = gate.build_base_args(
        Path("runner"), cfg, tmp_path, tmp_path, pack, pack, pack, work
    )
    effective = json.loads(Path(args[args.index("--request-json") + 1]).read_bytes())
    manifest = tomllib.loads((pack / "benchmark.toml").read_text())
    assert effective == dict(config, rule_applicability=manifest["rule-applicability"])
    assert "--include-ruf100" in args
    assert json.loads(archive.read_bytes()) == original
    all_rules = set(manifest["defaults"]) | set(manifest["supporting-rules"])
    assert all_rules == {
        query.parent.name for query in pack.glob("rules/*/query.ryoql")
    }
    budgets = tomllib.loads((GATE / "budgets.toml").read_text())
    for target in budgets["targets"].values():
        if target["mode"] == "python":
            assert target["expected_rules"] == len(all_rules)


def test_native_delta_preserves_adjudication_and_updates_dependent_rule(
    tmp_path, monkeypatch
):
    oracle = load("ruff_oracle")
    pack = tmp_path / "pack"
    for rule in ["RUF100", "E501"]:
        query = pack / "rules" / rule / "query.ryoql"
        query.parent.mkdir(parents=True)
        query.touch()
    binary = tmp_path / "ruff"
    binary.write_bytes(b"fixture")
    manifest = pack / "benchmark.toml"
    manifest.write_text(
        f'sha256 = ["{sha256(binary.read_bytes()).hexdigest()}"]\n'
        'defaults = ["RUF100"]\nsupporting-rules = ["E501"]\n'
    )
    request = tmp_path / "request.json"
    request.write_text(
        json.dumps(
            {"parser_configuration": "python-target=3.10", "selected_rules": ["RUF100"]}
        )
    )
    archive = tmp_path / "archive"
    archive.write_text("old-RUF100\nadjudicated\n")
    result = tmp_path / "result"
    monkeypatch.setattr(oracle.shutil, "which", lambda _: str(binary))

    def native(_binary, _root, _files, rules, target):
        assert target == "py310"
        if rules == {"RUF100", "E501"}:
            return Counter(["new-E501", "new-E501", "unchanged"])
        assert rules == {"RUF100"}
        return Counter(["old-RUF100", "unchanged"])

    monkeypatch.setattr(oracle, "native_findings", native)
    oracle.extend(pack, request, tmp_path, tmp_path / "files", archive, result, False)
    assert result.read_text().splitlines() == ["adjudicated", "new-E501", "new-E501"]
    (pack / "rules/E501/query.ryoql").unlink()
    with pytest.raises(ValueError, match="E501"):
        oracle.extend(
            pack, request, tmp_path, tmp_path / "files", archive, result, False
        )
