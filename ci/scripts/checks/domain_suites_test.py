"""Negative controls for the Ryo runtime suite gate, using a real libtest executable."""
import hashlib
import importlib.util
import subprocess
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location("domain_suites", ROOT / "crates/ryo/scripts/verify-domain-suites.py")
suites = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(suites)


def test_prescribed_cases_really_run_and_allocations_have_separate_processes(tmp_path):
    source = tmp_path / "suite.rs"
    source.write_text("""
mod suites {
    mod subject {
        mod allocations {
            use std::io::Write as _;
            fn record() {
                let mut file = std::fs::OpenOptions::new().create(true).append(true).open("workers").unwrap();
                writeln!(file, "{}", std::process::id()).unwrap();
            }
            #[test] fn first() { record(); }
            #[test] fn second() { record(); }
        }
    }
}
""")
    binary = tmp_path / "suite"
    subprocess.run(["rustc", "--test", source, "-o", binary], check=True)
    prefix = "suites::subject::allocations::"
    # A real libtest executable receives its args directly; Cargo normally strips its "--".
    launcher = tmp_path / "run"
    launcher.write_text('#!/bin/sh\nshift\nexec "$(dirname "$0")/suite" "$@"\n')
    launcher.chmod(0o755)
    required = {prefix + "first", prefix + "second"}
    suites.libtest([str(launcher)], [], tmp_path, required, isolated=True)
    workers = (tmp_path / "workers").read_text().splitlines()
    assert len(workers) == len(set(workers)) == 2
    with pytest.raises(ValueError, match="discovery: missing"):
        suites.libtest([str(launcher)], [], tmp_path, {"other::first"})
    source.write_text(source.read_text().replace("#[test] fn second", "#[test] #[ignore] fn second"))
    subprocess.run(["rustc", "--test", source, "-o", binary], check=True)
    with pytest.raises(ValueError, match="ignored"):
        suites.libtest([str(launcher)], [], tmp_path, required, isolated=True)


def test_only_declared_fixture_bytes_can_satisfy_the_case(tmp_path):
    artifact = tmp_path / "observations"
    artifact.write_bytes(b"captured inputs and independent answers")
    digest = hashlib.sha256(artifact.read_bytes()).hexdigest()
    manifest = tmp_path / "case.toml"
    text = f'''corpus_revision = "corpus-pin"
engine_revision = "producer-pin"
workload = "one observed operation"
[[files]]
path = "observations"
roles = ["input", "expected"]
sha256 = "{digest}"
'''
    manifest.write_text(text)
    suites.validate_fixture(manifest)
    manifest.write_text(text.replace('"corpus-pin"', '""'))
    with pytest.raises(ValueError, match="provenance"):
        suites.validate_fixture(manifest)
    manifest.write_text(text.replace('"input", "expected"', '"input"'))
    with pytest.raises(ValueError, match="expected results"):
        suites.validate_fixture(manifest)
    manifest.write_text(text.replace('path = "observations"', 'path = "../observations"'))
    with pytest.raises(ValueError, match="invalid fixture path"):
        suites.validate_fixture(manifest)
    manifest.write_text(text)
    (tmp_path / "observations-extra.bin").touch()
    with pytest.raises(ValueError, match=r"unlisted fixture files: observations-extra\.bin"):
        suites.validate_fixture(manifest)
    (tmp_path / "observations-extra.bin").unlink()
    artifact.write_bytes(b"candidate answers")
    with pytest.raises(ValueError, match="SHA-256 mismatch"):
        suites.validate_fixture(manifest)
