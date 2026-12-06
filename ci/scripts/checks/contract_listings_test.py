"""Regression checks for the public Ryo contract listing readers."""
from pathlib import Path
import subprocess
import sys

import pytest

CHECKS = Path(__file__).resolve().parents[3] / "crates/ryo/design/contracts/checks"


def check_listing(directory, checker, content):
    (directory / "api.txt").write_text(content + "\n")
    return subprocess.run(
        [sys.executable, CHECKS / checker, directory], capture_output=True, text=True, check=False
    )


WORKER = "pub struct ryo_demo::run::types::Buffers<S: ryo_table::Tables>"
OPEN = ("pub fn ryo_demo::run::service::open<T: ryo_table::Tables>"
        "(&impl ryo_table::StoreFactory<Store = T>) -> ryo_demo::Buffers<T>")


@pytest.mark.parametrize("bad", [
    OPEN.replace("service::open", "service::run"),
    OPEN.replace("run::service", "other::service"),
    OPEN.replace("&impl ryo_table::StoreFactory<Store = T>", "T"),
    OPEN.replace("service::open", "Run::open").replace("(&impl", "(&self, &impl"),
])
def test_only_constructor_can_receive_worker_factory(tmp_path, bad):
    assert check_listing(tmp_path, "check-di.py", f"# USE CASES\n{WORKER}\n{OPEN}").returncode == 0
    result = check_listing(tmp_path, "check-di.py", f"# USE CASES\n{WORKER}\n{bad}")
    assert result.returncode == 1 and ("worker store" in result.stdout or "store factory" in result.stdout)


WRAPPER = "demo::labels::types::Word"
MARKER = f"impl zerocopy::IntoBytes for {WRAPPER} where u64: zerocopy::IntoBytes"
WORD = f"""pub struct {WRAPPER}  [derives: zerocopy::IntoBytes]
impl core::convert::From<u64> for {WRAPPER}
impl core::convert::From<{WRAPPER}> for u64
{MARKER}"""


@pytest.mark.parametrize("bad", [
    WORD.replace("derives: zerocopy::IntoBytes", "derives: Clone"),
    WORD.replace("where u64", "where u32"),
    WORD.replace("where u64: zerocopy::IntoBytes", "where u64: zerocopy::Immutable"),
    WORD + ", u32: zerocopy::IntoBytes",
    WORD + "\npub fn demo::raw() -> u64",
])
def test_signed_marker_needs_its_real_derived_representation(tmp_path, bad):
    assert check_listing(tmp_path, "check-plain.py", WORD).returncode == 0
    result = check_listing(tmp_path, "check-plain.py", bad)
    assert result.returncode == 1 and "u" in result.stdout


def test_root_alias_requires_a_signed_neutral_type(tmp_path):
    header = "# demo  library ryo_demo\n"
    valid = header + "pub use instrumentation::PointName as Label\npub struct ryo_demo::Record { pub label: ryo_demo::Label }"
    assert check_listing(tmp_path, "check-types.py", valid).returncode == 0
    result = check_listing(tmp_path, "check-types.py", valid.replace("PointName", "Imaginary"))
    assert result.returncode == 1
    assert "instrumentation::Imaginary" in result.stdout and "ryo_demo::Label" in result.stdout
    missing = check_listing(tmp_path, "check-types.py", valid.replace(" as Label", ""))
    assert missing.returncode == 1 and "ryo_demo::Label" in missing.stdout
