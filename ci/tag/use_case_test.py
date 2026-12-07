"""What the `tag` job's use case promises, over fakes of every port."""

from __future__ import annotations

from ci.tag.manifest.interface import Manifest
from ci.tag.tags.interface import Tags
import pytest

from ci.tag.use_case import Refused, Request, UseCase, tag


class Journal:
    """Every call the fakes receive, in order."""

    def __init__(self) -> None:
        self.calls: list[tuple] = []


class FakeManifest(Manifest):
    """Each product's version per revision; a product missing from a revision has none there."""

    def __init__(self, journal: Journal, versions: dict[str, dict[str, str]]) -> None:
        self.journal = journal
        self.versions = versions

    def version(self, product: str, revision: str) -> str | None:
        self.journal.calls.append(("version", product, revision))
        return self.versions.get(revision, {}).get(product)


class FakeTags(Tags):
    """The tags that exist; by default every `UNCHANGED` version's, released before."""

    def __init__(self, journal: Journal, existing: set[str] | None = None) -> None:
        self.journal = journal
        self.existing = {tag(product, version) for product, version in UNCHANGED.items()} if existing is None else existing

    def exists(self, tag: str) -> bool:
        self.journal.calls.append(("exists", tag))
        return tag in self.existing

    def create(self, tag: str, revision: str) -> None:
        self.journal.calls.append(("create", tag, revision))
        self.existing.add(tag)


UNCHANGED = {"ryo": "0.1.1", "tastemaker": "0.1.0", "asymptote": "0.1.1"}


def versions(**head: str) -> dict[str, dict[str, str]]:
    """The parent at `UNCHANGED`, the head with `head`'s versions over it."""
    return {"HEAD^": dict(UNCHANGED), "HEAD": UNCHANGED | head}


def created(journal: Journal) -> list[tuple]:
    return [call for call in journal.calls if call[0] == "create"]


def test_a_tag_is_named_for_its_product_and_version() -> None:
    assert tag("tastemaker", "0.2.0") == "idiomatic-sh-tastemaker-v0.2.0"


def test_an_unreleased_sibling_is_never_consulted_or_tagged() -> None:
    journal = Journal()
    manifest = FakeManifest(journal, {"verified": {"asymptote": "0.2.0", "ryo": "0.9.0", "tastemaker": "0.8.0"}})
    new = "idiomatic-sh-asymptote-v0.2.0"
    assert UseCase(manifest, FakeTags(journal)).run(Request("asymptote", "verified", push=True)) == new
    assert journal.calls == [("version", "asymptote", "verified"), ("exists", new), ("create", new, "verified")]


def test_a_later_verified_commit_can_tag_its_own_pending_version_only_once() -> None:
    journal = Journal()
    use_case = UseCase(FakeManifest(journal, versions(ryo="0.2.0")), FakeTags(journal))
    request = Request("ryo", "HEAD", push=True)
    assert use_case.run(request) == "idiomatic-sh-ryo-v0.2.0"
    assert use_case.run(request) is None
    assert created(journal) == [("create", "idiomatic-sh-ryo-v0.2.0", "HEAD")]


def test_missing_product_or_version_cannot_create_any_tag() -> None:
    journal = Journal()
    use_case = UseCase(FakeManifest(journal, {"HEAD": {}}), FakeTags(journal))
    for product, refusal in [("other", "unknown product"), ("tastemaker", "declares no workspace version")]:
        with pytest.raises(Refused, match=refusal):
            use_case.run(Request(product, "HEAD", push=True))
    assert created(journal) == []
