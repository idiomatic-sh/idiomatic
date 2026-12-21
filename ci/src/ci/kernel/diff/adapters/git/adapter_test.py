from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from ...domain.types import DiffRange
from ...errors import DiffError
from ...fixtures.contract import BASE, HEAD, assert_contract
from . import factory


@pytest.fixture
def repository(tmp_path: Path) -> Path:
    def git(*args: str) -> None:
        subprocess.run(["git", *args], cwd=tmp_path, check=True, capture_output=True)

    git("init", "-q")
    git("config", "user.name", "Diff test")
    git("config", "user.email", "diff@example.invalid")
    git("config", "commit.gpgSign", "false")
    git("config", "tag.gpgSign", "false")
    for revision, files in (("before", BASE), ("after", HEAD)):
        for name, contents in files.items():
            path = tmp_path / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(contents)
        git("add", "-f", ".")
        git("commit", "-qm", revision)
        git("tag", revision)
        for name in files:
            (tmp_path / name).unlink()

    return tmp_path


def test_contract(repository: Path) -> None:
    assert_contract(factory.new(repository))


def test_ignores_ambient_repository(
    repository: Path,
    tmp_path_factory: pytest.TempPathFactory,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    other = tmp_path_factory.mktemp("other")
    subprocess.run(["git", "init", "-q", other], check=True)
    monkeypatch.setenv("GIT_DIR", str(other / ".git"))
    monkeypatch.setenv("GIT_WORK_TREE", str(other))

    assert_contract(factory.new(repository))


def test_paths_are_repo_relative_even_with_diff_relative(repository: Path) -> None:
    subprocess.run(["git", "config", "diff.relative", "true"], cwd=repository, check=True)
    subdirectory = repository / "nested"
    subdirectory.mkdir()
    assert_contract(factory.new(subdirectory))


def test_blob_ids_are_not_trees(repository: Path) -> None:
    before, after = subprocess.check_output(
        ["git", "rev-parse", "before:edit", "after:edit"], cwd=repository, text=True
    ).splitlines()
    port = factory.new(repository)
    for base, head in ((before, after), (before, "after"), ("before", after)):
        with pytest.raises(DiffError):
            port.diff(DiffRange(base, head))


def test_factory_keeps_the_adapter_private() -> None:
    assert not hasattr(factory, "GitAdapter")


def test_factory_defers_io_until_the_call(tmp_path: Path) -> None:
    port = factory.new(tmp_path / "missing")
    with pytest.raises(DiffError) as failure:
        port.diff(DiffRange("before", "after"))
    assert isinstance(failure.value.__cause__, OSError)
