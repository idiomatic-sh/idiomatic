"""Run the fuzz driver with a fake cargo-fuzz and a disposable product tree."""

import subprocess
from pathlib import Path

import pytest
from ci.cli.main import main
from ci.core.fuzz.outbound.corpus.adapters.cargo import factory
from ci.core.fuzz.outbound.corpus.fixtures import contract

from tools import install


@pytest.fixture
def product(tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)
    monkeypatch.delenv("FUZZ_SECONDS", raising=False)
    fuzz = Path("fuzz")
    fuzz.mkdir()
    (fuzz / "Cargo.toml").write_text('[workspace]\n[[bin]]\nname = "first"\n[[bin]]\nname = "second"\n')
    return fuzz


@pytest.mark.parametrize(
    ("env", "args", "seconds"),
    [
        (None, [], 120),
        ("8", [], 8),
        ("8", ["--seconds", "3"], 3),
    ],
)
def test_uses_pinned_nightly_per_target_and_reuses_corpus(product, monkeypatch, env, args, seconds):
    if env:
        monkeypatch.setenv("FUZZ_SECONDS", env)
    seed = product / "corpus/first/seed"
    seed.parent.mkdir(parents=True)
    seed.write_bytes(b"saved")
    calls = []

    def run(command, *, check):
        assert not check
        assert seed.read_bytes() == b"saved"
        calls.append(command)
        return subprocess.CompletedProcess(command, 0)

    monkeypatch.setattr(subprocess, "run", run)
    assert main(["fuzz", "corpus", *args]) == 0
    assert sorted(calls) == [
        ["cargo", f"+{install.nightly()}", "fuzz", "run", target, "--", f"-max_total_time={seconds}"]
        for target in ("first", "second")
    ]
    assert seed.read_bytes() == b"saved"


@pytest.mark.parametrize(
    ("status", "filename", "expected"),
    [
        (0, "crash-abc", 1),
        (0, "oom-abc", 1),
        (0, "timeout-abc", 1),
        (0, "leak-abc", 1),
        (0, "slow-unit-abc", 0),
        (77, "crash-abc", 77),
        (101, None, 101),
    ],
)
def test_crashes_and_process_failures_are_independently_fatal(
    product, monkeypatch, capsys, status, filename, expected
):
    artifact = product / "artifacts/first" / filename if filename else None

    def run(command, *, check):
        assert not check
        if command[4] == "first":
            if artifact:
                artifact.parent.mkdir(parents=True)
                artifact.write_bytes(b"reproducer")
            return subprocess.CompletedProcess(command, status)
        return subprocess.CompletedProcess(command, 0)

    monkeypatch.setattr(subprocess, "run", run)
    assert main(["fuzz", "corpus"]) == expected
    err = capsys.readouterr().err
    if artifact:
        assert (str(artifact) in err) == bool(expected)
        assert artifact.read_bytes() == b"reproducer"
    if status:
        assert f"first exited with {status}" in err


@pytest.mark.parametrize("seconds", ["0", "-1", "unbounded"])
def test_rejects_unbounded_budgets(monkeypatch, seconds):
    monkeypatch.setenv("FUZZ_SECONDS", seconds)
    with pytest.raises(SystemExit) as error:
        main(["fuzz", "corpus"])
    assert error.value.code == 2


@pytest.mark.parametrize(
    "manifest",
    [None, "[workspace]", "[[bin]]", "[invalid", "[[bin]]\nname = 1", '[[bin]]\nname = "a"\n[[bin]]\nname = "a"'],
)
def test_broken_or_empty_suite_is_an_error(product, capsys, manifest):
    path = product / "Cargo.toml"
    if manifest is None:
        path.unlink()
    else:
        path.write_text(manifest)
    assert main(["fuzz", "corpus"]) == 1
    assert str(path) in capsys.readouterr().err


def test_contract(monkeypatch, product, capsys):
    artifact = product / "artifacts/first/crash-1"
    artifact.parent.mkdir(parents=True)
    artifact.touch()
    monkeypatch.setattr(subprocess, "run", lambda args, **_: subprocess.CompletedProcess(args, 37))
    contract.check(factory.new())
    assert "crash artifact found at fuzz/artifacts/first/crash-1" in capsys.readouterr().err
