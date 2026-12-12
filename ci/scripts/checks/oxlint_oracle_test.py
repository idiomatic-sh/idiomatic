"""Check the finding identity used to compare giant TypeScript workloads."""

import runpy
from pathlib import Path

import pytest

ORACLE = Path(__file__).resolve().parents[3] / "tools/perf/e2e-gate/oxlint_oracle.py"
finding = runpy.run_path(str(ORACLE))["finding"]


def test_first_label_is_the_anchor_even_when_context_comes_earlier_in_the_file():
    row = {
        "filename": "src/main.ts",
        "code": "typescript(no-non-null-asserted-optional-chain)",
        "labels": [
            {"span": {"offset": 17, "length": 1}},
            {"span": {"offset": 10, "length": 2}},
        ],
    }
    rule = "typescript.no-non-null-asserted-optional-chain"
    assert finding(row, {row["filename"]}, {rule}) == {
        "rule": rule,
        "file": "src/main.ts",
        "start": 17,
        "end": 18,
    }


@pytest.mark.parametrize(
    "files,rules", [({"other.ts"}, {"eslint.example"}), ({"a.ts"}, {"eslint.other"})]
)
def test_diagnostic_must_belong_to_the_selected_workload(files, rules):
    row = {
        "filename": "a.ts",
        "code": "eslint(example)",
        "labels": [{"span": {"offset": 0, "length": 1}}],
    }
    with pytest.raises(ValueError, match="outside the workload"):
        finding(row, files, rules)
