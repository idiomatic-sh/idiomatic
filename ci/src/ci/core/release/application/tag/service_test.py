"""What the `tag` job's service promises, over fakes of every port."""

from __future__ import annotations

import pytest

from ci.core.release.application.tag.service import Service
from ci.core.release.domain.tag.errors import Refused
from ci.core.release.domain.tag.types import Request
from ci.core.release.outbound.registry.fixtures.fake import FakeRegistry
from ci.core.release.outbound.registry.types import PublishedCrate
from ci.core.release.outbound.tags.fixtures.fake import UNCHANGED, FakeTags
from ci.core.release.outbound.verification.fixtures.fake import FakeVerification
from ci.core.release.outbound.versions.fixtures.fake import FakeManifest
from ci.kernel.products.domain.types import tag


class Journal:
    """Every call the fakes receive, in order."""

    def __init__(self) -> None:
        self.calls: list[tuple] = []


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
    name = Service(
        FakeVerification(frozenset(UNCHANGED)),
        manifest,
        FakeTags(journal),
        FakeRegistry(journal),
    ).execute(Request("HEAD", product, push=True))
    assert name == tag(product, "0.2.0")
    assert journal.calls == [
        ("version", product, "HEAD"),
        ("exists", name),
        ("published_crates", product, "HEAD", "0.2.0"),
        ("create", name, "HEAD"),
    ]


def test_existing_tags_are_never_moved():
    journal = Journal()
    job = Service(
        FakeVerification(frozenset(UNCHANGED)),
        FakeManifest(journal, versions()),
        FakeTags(journal),
        FakeRegistry(journal),
    )
    with pytest.raises(Refused, match="already exists"):
        job.execute(Request("HEAD", "ryo", push=True))
    assert not created(journal)


@pytest.mark.parametrize("products", [frozenset(), {"asymptote"}])
def test_missing_product_verdict_refuses_tagging(products):
    class OtherVerdict:
        def products(self, revision, *, require_tip):
            assert require_tip
            return products

    journal = Journal()
    job = Service(
        OtherVerdict(),
        FakeManifest(journal, versions(ryo="0.2.0")),
        FakeTags(journal),
        FakeRegistry(journal),
    )
    with pytest.raises(Refused, match="gate verified ryo"):
        job.execute(Request("HEAD", "ryo", push=True))
    assert not created(journal)


def test_invalid_verification_evidence_is_refused_before_tagging():
    class InvalidVerdict:
        def products(self, revision, *, require_tip):
            raise ValueError("invalid verified product list")

    journal = Journal()
    job = Service(
        InvalidVerdict(),
        FakeManifest(journal, versions(ryo="0.2.0")),
        FakeTags(journal),
        FakeRegistry(journal),
    )
    with pytest.raises(Refused, match="invalid verified product list"):
        job.execute(Request("HEAD", "ryo", push=True))
    assert not created(journal)


def test_already_published_crate_on_crates_io_refuses_tagging():
    journal = Journal()
    registry = FakeRegistry(
        journal,
        {
            ("ryo", "0.5.0"): (
                PublishedCrate("idiomatic-sh-ryo-operators", "0.5.0"),
                PublishedCrate("idiomatic-sh-ryo-plan", "0.5.0"),
            )
        },
    )
    job = Service(
        FakeVerification(frozenset(UNCHANGED)),
        FakeManifest(journal, versions(ryo="0.5.0")),
        FakeTags(journal),
        registry,
    )
    with pytest.raises(
        Refused,
        match=r"the package registry already has ryo version 0\.5\.0 published for: idiomatic-sh-ryo-operators 0\.5\.0, idiomatic-sh-ryo-plan 0\.5\.0",
    ):
        job.execute(Request("HEAD", "ryo", push=True))
    assert not created(journal)


def test_registry_discovery_failure_aborts_tagging_with_no_tag_created():
    class FailingRegistry:
        def published_crates(self, product, revision, version):
            raise RuntimeError(f"git archive failed for {product}@{revision}")

    journal = Journal()
    job = Service(
        FakeVerification(frozenset(UNCHANGED)),
        FakeManifest(journal, versions(ryo="0.5.0")),
        FakeTags(journal),
        FailingRegistry(),
    )
    with pytest.raises(RuntimeError, match="git archive failed"):
        job.execute(Request("HEAD", "ryo", push=True))
    assert not created(journal)


def test_tip_advancing_during_registry_check_aborts_tag_creation():
    class ShiftingTipVerification:
        def __init__(self) -> None:
            self.calls = 0

        def products(self, revision, *, require_tip):
            assert require_tip
            self.calls += 1
            return frozenset(UNCHANGED) if self.calls == 1 else frozenset()

    journal = Journal()
    job = Service(
        ShiftingTipVerification(),
        FakeManifest(journal, versions(ryo="0.5.0")),
        FakeTags(journal),
        FakeRegistry(journal),
    )
    with pytest.raises(Refused, match="main tip advanced"):
        job.execute(Request("HEAD", "ryo", push=True))
    assert not created(journal)


def test_unknown_product_is_refused_before_any_lookup():
    journal = Journal()
    job = Service(
        FakeVerification(frozenset(UNCHANGED)),
        FakeManifest(journal, versions()),
        FakeTags(journal),
        FakeRegistry(journal),
    )
    with pytest.raises(Refused, match="unknown product"):
        job.execute(Request("HEAD", "other", push=True))
    assert journal.calls == []


def test_standalone_crate_requires_its_verified_product_before_tagging():
    journal = Journal()
    manifest = FakeManifest(journal, versions(instrumentation="0.1.1"))
    partial = Service(
        FakeVerification(frozenset({"tastemaker", "asymptote"})),
        manifest,
        FakeTags(journal),
        FakeRegistry(journal),
    )
    with pytest.raises(Refused, match="gate verified instrumentation"):
        partial.execute(Request("HEAD", "instrumentation", push=True))
    assert not created(journal)
    full = Service(
        FakeVerification(frozenset({"ryo"})),
        manifest,
        FakeTags(journal),
        FakeRegistry(journal),
    )
    assert full.execute(Request("HEAD", "instrumentation", push=True)) == "idiomatic-sh-instrumentation-v0.1.1"
    assert created(journal) == [("create", "idiomatic-sh-instrumentation-v0.1.1", "HEAD")]
