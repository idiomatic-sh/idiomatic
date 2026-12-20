"""What the GitHub adapter of `tags` promises beside the port's contract, proven
without running `gh`."""

from __future__ import annotations

import json
import subprocess
from unittest.mock import Mock

import pytest

from ci.dispatch.tags.adapters.github.adapter import GithubTags
from ci.dispatch.tags.interface_test import conforms


def test_the_github_adapter_implements_the_port() -> None:
    """It is a `tags` adapter."""
    conforms(GithubTags)


def test_matching_tag_is_returned_without_refs_prefix(monkeypatch) -> None:
    calls: list[list[str]] = []
    payload = [
        {"ref": "refs/tags/idiomatic-sh-ryo-v0.2.0-rc1", "object": {"sha": "2222222"}},
        {"ref": "refs/tags/idiomatic-sh-ryo-v0.1.0", "object": {"sha": "1111111"}},
        {"ref": "refs/tags/idiomatic-sh-ryo-v0.2.0", "object": {"sha": "2222222"}},
    ]

    def fake_run(argv, **kwargs):
        calls.append(argv)
        return subprocess.CompletedProcess(argv, 0, json.dumps(payload), "")

    monkeypatch.setattr(subprocess, "run", fake_run)
    manifest = Mock()
    manifest.version.return_value = "0.2.0"
    adapter = GithubTags(manifest, "idiomatic-sh/idiomatic")
    assert adapter.tag_for_commit("ryo", "2222222") == "idiomatic-sh-ryo-v0.2.0"
    manifest.version.assert_called_once_with("ryo", "2222222")
    assert adapter.tag_for_commit("ryo", "3333333") is None
    assert calls[0] == ["gh", "api", "repos/idiomatic-sh/idiomatic/git/matching-refs/tags/idiomatic-sh-ryo-v0.2.0"]


def test_missing_repository_raises(monkeypatch) -> None:
    monkeypatch.delenv("GITHUB_REPOSITORY", raising=False)
    with pytest.raises(RuntimeError, match="GITHUB_REPOSITORY"):
        GithubTags(Mock()).tag_for_commit("ryo", "2222222")
