"""What the pypi adapter of `smoke` promises beside the port's contract, proven
without running the tool it wraps."""

from __future__ import annotations

import subprocess

from ci.core.release.domain.publish.types import Artifact, Product
from ci.core.release.outbound.smoke.adapters.pypi import factory as smoke_factory
from ci.core.release.outbound.smoke.fixtures import contract


def test_the_wheel_installs_without_the_index_and_runs_both_ways(tmp_path, monkeypatch) -> None:
    pypi = tmp_path / "projects/demo/distribution/pypi"
    pypi.mkdir(parents=True)
    (pypi / "pyproject.toml").write_text('[tool.maturin]\nmodule-name = "org_demo"\n')
    calls = []

    def fake(argv, **_):
        calls.append(argv)
        return subprocess.CompletedProcess(argv, 0, "demo 1.2.3\n" if argv[-1] == "--version" else "", "")

    monkeypatch.setattr(subprocess, "run", fake)
    product = Product("demo", "demo-cli", "1.2.3", "MIT", "", False, "demo", ())
    contract.check(smoke_factory.new(tmp_path), product, [Artifact("pypi", tmp_path / "demo.whl", "x")], tmp_path)
    assert calls[1] == [
        "uv",
        "pip",
        "install",
        "--python",
        str(tmp_path / "venv/bin/python"),
        "--no-index",
        "--no-deps",
        str(tmp_path / "demo.whl"),
    ]
    assert calls[2] == [str(tmp_path / "venv/bin/demo"), "--version"]
    assert calls[3][1:] == ["-m", "org_demo", "--version"]
