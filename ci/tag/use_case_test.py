"""What the `tag` job's use case promises, over fakes of every port."""

from __future__ import annotations

import pytest

from ci.tag.manifest.interface import Manifest
from ci.tag.tags.interface import Tags
from ci.tag.use_case import Refused, Request, UseCase, tag


class FakeVerification:
    def products(self, revision, *, require_tip=False):
        assert revision == "HEAD" and require_tip
        return frozenset(UNCHANGED)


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


@pytest.mark.parametrize("product", UNCHANGED)
def test_only_the_selected_product_is_tagged_even_with_multiple_pending_versions(product):
    journal = Journal()
    manifest = FakeManifest(journal, versions(**dict.fromkeys(UNCHANGED, "0.2.0")))
    name = UseCase(FakeVerification(), manifest, FakeTags(journal)).run(Request("HEAD", product, push=True))
    assert name == tag(product, "0.2.0")
    assert journal.calls == [("version", product, "HEAD"), ("exists", name), ("create", name, "HEAD")]


def test_existing_tags_are_never_moved():
    journal = Journal()
    job = UseCase(FakeVerification(), FakeManifest(journal, versions()), FakeTags(journal))
    with pytest.raises(Refused, match="already exists"):
        job.run(Request("HEAD", "ryo", push=True))
    assert not created(journal)


@pytest.mark.parametrize("products", [frozenset(), {"asymptote"}])
def test_missing_product_verdict_refuses_tagging(products):
    class OtherVerdict:
        def products(self, revision, *, require_tip):
            assert require_tip
            return products

    journal = Journal()
    job = UseCase(OtherVerdict(), FakeManifest(journal, versions(ryo="0.2.0")), FakeTags(journal))
    with pytest.raises(Refused, match="gate verified ryo"):
        job.run(Request("HEAD", "ryo", push=True))
    assert not created(journal)


def test_invalid_verification_evidence_is_refused_before_tagging():
    class InvalidVerdict:
        def products(self, revision, *, require_tip):
            raise ValueError("invalid verified product list")

    journal = Journal()
    job = UseCase(InvalidVerdict(), FakeManifest(journal, versions(ryo="0.2.0")), FakeTags(journal))
    with pytest.raises(Refused, match="invalid verified product list"):
        job.run(Request("HEAD", "ryo", push=True))
    assert not created(journal)


def test_unknown_product_is_refused_before_any_lookup():
    journal = Journal()
    job = UseCase(FakeVerification(), FakeManifest(journal, versions()), FakeTags(journal))
    with pytest.raises(Refused, match="unknown product"):
        job.run(Request("HEAD", "other", push=True))
    assert journal.calls == []
