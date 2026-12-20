"""What the `tag` job's use case promises, over fakes of every port."""

from __future__ import annotations

import pytest

from ci.tag.manifest.interface import Manifest
from ci.tag.tags.interface import Tags
from ci.tag.use_case import Refused, Request, UseCase, tag


class FakeVerification:
    def products(self, revision, run_id=None):
        assert (revision, run_id) == ("HEAD", 42)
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


def test_a_commit_whose_versions_are_all_tagged_releases_nothing() -> None:
    journal = Journal()
    assert UseCase(FakeVerification(), FakeManifest(journal, versions()), FakeTags(journal)).run(Request("HEAD", push=True, check_run=42)) == ()
    assert created(journal) == []


@pytest.mark.parametrize("missing", ["triggering check run", "successful gate job", "Verified products step"])
def test_missing_evidence_refuses_tagging_before_any_version_or_tag_lookup(missing):
    class MissingEvidence:
        def products(self, revision, run_id):
            assert (revision, run_id) == ("HEAD", 42)
            raise Refused(f"missing {missing}")

    journal = Journal()
    job = UseCase(MissingEvidence(), FakeManifest(journal, versions()), FakeTags(journal, existing=set()))
    with pytest.raises(Refused, match=missing):
        job.run(Request("HEAD", push=True, check_run=42))
    assert journal.calls == []


def test_invalid_verification_evidence_is_refused_before_tagging():
    class InvalidVerdict:
        def products(self, revision, run_id):
            raise ValueError("invalid verified product list")

    journal = Journal()
    job = UseCase(InvalidVerdict(), FakeManifest(journal, versions()), FakeTags(journal))
    with pytest.raises(Refused, match="check run 42: invalid verified product list"):
        job.run(Request("HEAD", push=True, check_run=42))
    assert journal.calls == []


def test_an_explicit_empty_verdict_leaves_pending_versions_untagged():
    class EmptyVerdict:
        def products(self, revision, run_id):
            assert (revision, run_id) == ("HEAD", 42)
            return frozenset()

    journal = Journal()
    job = UseCase(EmptyVerdict(), FakeManifest(journal, versions()), FakeTags(journal, existing=set()))
    assert job.run(Request("HEAD", push=True, check_run=42)) == ()
    assert journal.calls == []


def test_a_version_an_earlier_commit_set_and_left_untagged_is_released() -> None:
    """The commit that changed ryo's version had a red check, so nothing tagged it; the next green commit releases it."""
    journal = Journal()
    manifest = FakeManifest(journal, {"HEAD^": UNCHANGED | {"ryo": "0.2.0"}, "HEAD": UNCHANGED | {"ryo": "0.2.0"}})
    assert UseCase(FakeVerification(), manifest, FakeTags(journal)).run(Request("HEAD", push=True, check_run=42)) == ("ryo",)
    assert created(journal) == [("create", "idiomatic-sh-ryo-v0.2.0", "HEAD")]


def test_each_product_whose_version_changed_is_released_and_tagged_at_the_commit() -> None:
    journal = Journal()
    use_case = UseCase(FakeVerification(), FakeManifest(journal, versions(ryo="0.2.0", asymptote="0.1.2")), FakeTags(journal))
    assert use_case.run(Request("HEAD", push=True, check_run=42)) == ("ryo", "asymptote")
    assert created(journal) == [("create", "idiomatic-sh-ryo-v0.2.0", "HEAD"), ("create", "idiomatic-sh-asymptote-v0.1.2", "HEAD")]


def test_a_dry_run_names_the_products_and_creates_no_tag() -> None:
    journal = Journal()
    use_case = UseCase(FakeVerification(), FakeManifest(journal, versions(tastemaker="0.2.0")), FakeTags(journal))
    assert use_case.run(Request("HEAD", push=False)) == ("tastemaker",)
    assert created(journal) == []


def test_a_version_whose_tag_exists_is_not_released_again() -> None:
    """A rerun of the release finds the tags its first run created."""
    journal = Journal()
    tags = FakeTags(journal)
    tags.existing.add("idiomatic-sh-ryo-v0.2.0")
    assert UseCase(FakeVerification(), FakeManifest(journal, versions(ryo="0.2.0", tastemaker="0.2.0")), tags).run(Request("HEAD", push=True, check_run=42)) == ("tastemaker",)
    assert created(journal) == [("create", "idiomatic-sh-tastemaker-v0.2.0", "HEAD")]


def test_a_product_new_in_the_commit_is_released() -> None:
    journal = Journal()
    manifest = FakeManifest(journal, {"HEAD^": {"ryo": "0.1.1"}, "HEAD": {"ryo": "0.1.1", "tastemaker": "0.1.0", "asymptote": "0.1.0"}})
    assert UseCase(FakeVerification(), manifest, FakeTags(journal, {"idiomatic-sh-ryo-v0.1.1"})).run(Request("HEAD", push=False)) == ("tastemaker", "asymptote")


def test_a_product_without_a_version_at_the_commit_is_refused_before_any_tag() -> None:
    journal = Journal()
    manifest = FakeManifest(journal, {"HEAD^": dict(UNCHANGED), "HEAD": {"ryo": "0.2.0", "tastemaker": "0.1.0"}})
    with pytest.raises(Refused, match="projects/asymptote/Cargo.toml declares no workspace version at HEAD"):
        UseCase(FakeVerification(), manifest, FakeTags(journal)).run(Request("HEAD", push=True, check_run=42))
    assert created(journal) == []


def test_a_removed_tag_cannot_expand_the_verified_product_set():
    class OnlyRyo:
        def products(self, revision, run_id):
            assert (revision, run_id) == ("HEAD", 42)
            return {"ryo"}

    journal = Journal()
    tags = FakeTags(journal, existing=set())
    job = UseCase(OnlyRyo(), FakeManifest(journal, versions(ryo="0.2.0")), tags)
    assert job.run(Request("HEAD", push=True, check_run=42)) == ("ryo",)
    assert created(journal) == [("create", "idiomatic-sh-ryo-v0.2.0", "HEAD")]
