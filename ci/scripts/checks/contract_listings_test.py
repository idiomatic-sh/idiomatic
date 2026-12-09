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


def test_review_obligations_cover_live_specs_and_require_real_evidence(tmp_path):
    """Exercise the registered template checker on the complete current catalog and planted failures."""
    import shutil

    root = CHECKS.parent
    repository = root.parents[3]
    clone = tmp_path / "checkout"
    inputs = set(root.rglob("*.md")) | set(CHECKS.glob("*.py"))
    inputs.add(repository / ".agents/skills/ryo-domain-ownership/SKILL.md")
    for tool in ("benchmark", "profiler"):
        inputs.add(repository / "crates/ryo/tools" / tool / "README.md")
    standalone = repository / "tools/perf/instrumentation/interface"
    inputs.update(standalone / item for item in ("README.md", "checks/isolated.py", "checks/off.py",
                                                "checks/api.txt", "checks/api-recording.txt", "tests/recording.rs"))
    for source in inputs:
        copy = clone / source.relative_to(repository)
        copy.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, copy)
    contracts = clone / root.relative_to(repository)
    command = [sys.executable, contracts / "checks/templates.py", "--qa"]

    def verdict():
        return subprocess.run(command, capture_output=True, text=True, check=False)

    result = verdict()
    assert result.returncode == 0, result.stdout
    spec = contracts / "domain/table/spec.md"
    original = spec.read_text()
    for broken, reason in [
        (original.replace("## QA checklist", "## Old review"), "expected one visible QA checklist"),
        (original.replace("- [ ] Can the caller", "- [x] Can the caller"), "pre-checked review obligations"),
        (original.replace("#67-injection)", "#63-directories)"), "differ from their role"),
        (original.replace("#67-injection)", "#unwritten-rule)"), "missing review heading"),
        (original.replace("](qa.md)", "](../symbols/qa.md)"), "missing QA reference qa.md"),
    ]:
        spec.write_text(broken)
        result = verdict()
        assert result.returncode == 1 and reason in result.stdout, result.stdout
    spec.write_text(original)
    edge = contracts / "edges/sdk/spec.md"
    contents = edge.read_text()
    edge.write_text(contents.replace("#64-which-namespace-uses-which-crate-spec)", "#63-directories)"))
    result = verdict()
    assert result.returncode == 1 and "differ from their role" in result.stdout
    edge.write_text(contents)
    (contracts / "domain/table/qa.md").unlink()
    result = verdict()
    assert result.returncode == 1 and "missing QA reference qa.md" in result.stdout
    (clone / "tools/perf/instrumentation/interface/checks/off.py").unlink()
    result = verdict()
    assert result.returncode == 1 and "missing package-local proof checks/off.py" in result.stdout
