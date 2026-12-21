"""The growth comparison uses a kernel-isolated CPU permitted by the process when available."""

import subprocess
from pathlib import Path

import pytest

SCRIPT = Path(__file__).resolve().parents[5] / "projects/ryo/scripts/compare-domain-growth.sh"


@pytest.mark.parametrize(
    ("allowed", "isolated", "expected"),
    [
        ("0-9", "9", "9"),
        ("1,4-6,9-12", "0,3-5,8-10", "4"),
        ("0-3,7,10-12", "4-6,9,11-13", "11"),
        ("2,4-7", "0-1,8", "2"),
        ("3-6,9", "", "3"),
        ("9", "9", "9"),
    ],
)
def test_cpu_for_both_arms(allowed, isolated, expected):
    selected = subprocess.check_output(
        ["bash", "-c", 'source "$1"; select_cpu "$2" "$3"', "test", SCRIPT, allowed, isolated],
        text=True,
    )
    assert selected.strip() == expected
