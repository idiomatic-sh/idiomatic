import json
import subprocess
from pathlib import Path

import pytest
import tomllib
from ci.core.performance.outbound.allocations.adapters.dhat import factory
from ci.core.performance.outbound.allocations.adapters.dhat.adapter import report
from ci.core.performance.outbound.allocations.fixtures import contract

ROW = "DHAT\tscan/rows\ttotal-blocks=9000\tmax-bytes=91"


@pytest.mark.parametrize(
    ("lines", "message"),
    [
        ([ROW, ROW.replace("9000", "1")], "duplicate DHAT benchmark"),
        ([ROW + "\ttotal-blocks=1"], "duplicate DHAT counter"),
        ([ROW.split("\tmax-bytes")[0]], "missing DHAT counters"),
        ([ROW.replace("scan/rows", "")], "missing DHAT benchmark"),
        ([ROW.replace("9000", "-1")], "invalid DHAT counter"),
        ([ROW.replace("max-bytes", "other")], "invalid DHAT counter"),
        ([], "expected 1 DHAT benchmarks"),
        ([ROW, ROW.replace("scan/rows", "scan/more")], "expected 1 DHAT benchmarks"),
        ([ROW.replace("scan/rows", " scan/rows")], "missing DHAT benchmark"),
    ],
)
def test_incomplete_or_ambiguous_observations_fail(lines, message):
    with pytest.raises(ValueError, match=message):
        report(lines, "DHAT", 1)


def test_configured_allocation_filter_checks_every_row_before_emitting_bmf():
    root = Path(__file__).resolve().parents[9] / "projects/ryo"
    tools = tomllib.loads((root / "asymptote.toml").read_text())["tools"]
    command = next(t["run"] for t in tools if t["id"] == "memory-allocation")
    assert command == [
        "cargo",
        "bench",
        "--locked",
        "--package",
        "idiomatic-sh-ryo-engine",
        "--all-features",
        "--bench",
        "allocations",
    ]

    filter_command = [
        "uv",
        "run",
        "--project",
        "../../ci",
        "--locked",
        "ci",
        "performance",
        "allocations",
        "--marker",
        "RYO_DHAT_BMF",
        "--count",
        "1",
    ]
    count = 1

    def parse(output):
        return subprocess.run(
            filter_command,
            cwd=root,
            input=f"running {count} tests\n{output}test result: ok\n",
            capture_output=True,
            text=True,
            check=False,
        )

    records = "".join(f"RYO_DHAT_BMF\tscan/{i}\tmax-bytes=91\ttotal-blocks={i}\n" for i in range(count))
    valid = parse(records)
    assert valid.returncode == 0, valid.stderr
    assert json.loads(valid.stdout) == {
        f"scan/{i}": {"total-blocks": {"value": i}, "max-bytes": {"value": 91}} for i in range(count)
    }
    incomplete = parse(records.rsplit("RYO_DHAT_BMF", 1)[0])
    assert incomplete.returncode != 0
    assert not incomplete.stdout
    assert f"expected {count} DHAT benchmarks, got {count - 1}" in incomplete.stderr
    invalid = parse(records.replace("max-bytes=91\t", "", 1))
    assert invalid.returncode != 0
    assert not invalid.stdout
    assert "scan/0" in invalid.stderr and "max-bytes" in invalid.stderr


def test_contract(monkeypatch, capsys):
    import sys
    from io import StringIO

    rows = "".join(f"MARKER\trow/{i}\ttotal-blocks=10\tmax-bytes=5\n" for i in range(5))
    monkeypatch.setattr(sys, "stdin", StringIO(rows))
    contract.check(factory.new())
    assert len(json.loads(capsys.readouterr().out)) == 5
