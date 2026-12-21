"""What the GitHub adapter of `publish` promises beside the port's contract, proven
without running `gh`."""

from __future__ import annotations

import hashlib
import subprocess

import pytest
from ci.core.release.domain.publish.types import Artifact, Product
from ci.core.release.outbound.publish.adapters.github import factory as publish_factory
from ci.core.release.outbound.publish.fixtures import contract


def make_product() -> Product:
    return Product(
        "asymptote",
        "idiomatic-sh-asymptote",
        "0.2.0",
        "MIT",
        "https://github.com/idiomatic-sh/idiomatic",
        True,
        "asymptote",
        ("x86_64-unknown-linux-gnu",),
    )


def test_dry_run_writes_sha256sums_without_calling_gh(tmp_path, monkeypatch) -> None:
    archives = tmp_path / "dist/archives/idiomatic-sh-asymptote-v0.2.0"
    archives.mkdir(parents=True)
    linux = archives / "idiomatic-sh-asymptote-x86_64-unknown-linux-gnu.tar.gz"
    linux.write_bytes(b"linux-binary")
    mac = archives / "idiomatic-sh-asymptote-aarch64-apple-darwin.tar.gz"
    mac.write_bytes(b"mac-binary")

    calls: list[list[str]] = []
    monkeypatch.setattr(subprocess, "run", lambda argv, **kwargs: calls.append(argv))

    publisher = publish_factory.new(tmp_path)
    contract.check(publisher, make_product(), Artifact("github", linux, "x86_64-unknown-linux-gnu"), dry_run=True)
    publisher.publish(make_product(), Artifact("github", mac, "aarch64-apple-darwin"), dry_run=True)
    assert calls == []
    expected = (
        f"{hashlib.sha256(b'mac-binary').hexdigest()}  {mac.name}\n"
        f"{hashlib.sha256(b'linux-binary').hexdigest()}  {linux.name}\n"
    )
    assert (archives / "SHA256SUMS").read_text(encoding="utf-8") == expected


def test_publish_creates_uploads_and_publishes_release_once_per_tag(tmp_path, monkeypatch) -> None:
    archives = tmp_path / "dist/archives/idiomatic-sh-asymptote-v0.2.0"
    archives.mkdir(parents=True)
    linux = archives / "idiomatic-sh-asymptote-x86_64-unknown-linux-gnu.tar.gz"
    linux.write_bytes(b"linux-binary")
    mac = archives / "idiomatic-sh-asymptote-aarch64-apple-darwin.tar.gz"
    mac.write_bytes(b"mac-binary")

    calls: list[list[str]] = []

    def fake_run(argv, **kwargs):
        calls.append(argv)
        stdout = "deadbeef1234\n" if argv[:2] == ["git", "rev-parse"] else ""
        return subprocess.CompletedProcess(argv, 0, stdout, "")

    monkeypatch.setattr(subprocess, "run", fake_run)
    monkeypatch.setenv("GH_TOKEN", "token")

    publisher = publish_factory.new(tmp_path)
    publisher.publish(make_product(), Artifact("github", linux, "x86_64-unknown-linux-gnu"), dry_run=False)
    publisher.publish(make_product(), Artifact("github", mac, "aarch64-apple-darwin"), dry_run=False)

    assert calls == [
        ["git", "rev-parse", "HEAD"],
        [
            "gh",
            "release",
            "create",
            "idiomatic-sh-asymptote-v0.2.0",
            "--draft",
            "--target",
            "deadbeef1234",
            "--title",
            "idiomatic-sh-asymptote-v0.2.0",
            "--generate-notes",
        ],
        [
            "gh",
            "release",
            "upload",
            "idiomatic-sh-asymptote-v0.2.0",
            str(archives / "SHA256SUMS"),
            str(mac),
            str(linux),
        ],
        ["gh", "release", "edit", "idiomatic-sh-asymptote-v0.2.0", "--draft=false"],
    ]


def test_publish_without_gh_token_raises(tmp_path, monkeypatch) -> None:
    archives = tmp_path / "dist/archives/idiomatic-sh-asymptote-v0.2.0"
    archives.mkdir(parents=True)
    linux = archives / "idiomatic-sh-asymptote-x86_64-unknown-linux-gnu.tar.gz"
    linux.write_bytes(b"linux-binary")
    monkeypatch.delenv("GH_TOKEN", raising=False)
    with pytest.raises(RuntimeError, match="GH_TOKEN"):
        publish_factory.new(tmp_path).publish(
            make_product(), Artifact("github", linux, "x86_64-unknown-linux-gnu"), dry_run=False
        )
