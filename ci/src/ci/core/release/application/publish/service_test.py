"""What the `release` job's service promises, over fakes of every port."""

from __future__ import annotations

from pathlib import Path

import pytest

from ci.core.release.application.publish.service import Service
from ci.core.release.application.publish.types import Registry
from ci.core.release.domain.publish.errors import Refused
from ci.core.release.domain.publish.types import SHARED, Artifact, Product, Request
from ci.core.release.outbound.build.interface import BuildOutboundPort as Build
from ci.core.release.outbound.manifest.fixtures.fake import (
    TARGETS,
    FakeManifest,
)


class FakeVerification:
    def products(self, revision, *, require_tip=False):
        assert revision == "HEAD" and not require_tip
        return frozenset({"alpha"})


class Journal:
    """Every call the fakes receive, in order."""

    def __init__(self) -> None:
        self.calls: list[tuple] = []


from ci.core.release.outbound.build.fixtures.fake import FakeBuild
from ci.core.release.outbound.publish.fixtures.fake import FakePublish
from ci.core.release.outbound.smoke.fixtures.fake import FakeSmoke


def registries(journal: Journal, failing: str = "") -> dict[str, Registry]:
    return {
        name: Registry(
            FakeBuild(name, journal),
            # Cargo's package is the source itself and the release's archives are uploaded by the workflow: nothing to install.
            None if name in ("source", "archives") else FakeSmoke(name, journal, name == failing),
            # The archives upload through the workflow.
            None if name == "archives" else FakePublish(name, journal),
        )
        for name in ("source", "launcher", "wheels", "archives")
    }


def request(dry_run: bool = True, products: tuple[str, ...] = ()) -> Request:
    return Request(products, dry_run, Path("/scratch"), "refs/tags/idiomatic-sh-alpha-v0.1.0")


def test_a_dry_run_builds_smokes_and_dry_publishes_every_registry_of_every_product_for_every_target() -> None:
    journal = Journal()
    assert Service(FakeVerification(), FakeManifest(), registries(journal)).execute(request()) == 0
    built = [call for call in journal.calls if call[0] == "build"]
    assert built == [
        ("build", registry, name, scope)
        for registry in ("source", "launcher", "wheels", "archives")
        for name in ("alpha", "beta")
        for scope in (*TARGETS, SHARED)
    ]
    published = [call for call in journal.calls if call[0] == "publish"]
    assert len(published) == 2 * 3 * (len(TARGETS) + 1)
    assert all(call[4] is True for call in published), "a dry run uploads nothing"


def test_only_what_this_machine_can_run_is_smoked() -> None:
    journal = Journal()
    Service(FakeVerification(), FakeManifest(("alpha",)), registries(journal)).execute(request())
    smoked = [call for call in journal.calls if call[0] == "smoke"]
    assert smoked == [("smoke", "launcher", "alpha", 2), ("smoke", "wheels", "alpha", 2)], (
        "the host's package and what every target shares"
    )


def test_each_registry_builds_then_smokes_before_anything_is_published() -> None:
    journal = Journal()
    Service(FakeVerification(), FakeManifest(("alpha",)), registries(journal)).execute(request())
    kinds = [call[0] for call in journal.calls]
    assert "publish" not in kinds[: kinds.index("smoke")]
    assert kinds.index("publish") > max(index for index, kind in enumerate(kinds) if kind in ("build", "smoke"))


def test_a_publish_dry_runs_everything_first_then_uploads_crates_io_before_npm_and_pypi() -> None:
    journal = Journal()
    Service(FakeVerification(), FakeManifest(("alpha",)), registries(journal)).execute(request(dry_run=False))
    published = [call for call in journal.calls if call[0] == "publish"]
    each = len(TARGETS) + 1
    assert [call[4] for call in published[: 3 * each]] == [True] * (3 * each), "the dry run passes for everything first"
    assert [call[1] for call in published[3 * each :]] == ["source"] * each + ["launcher"] * each + ["wheels"] * each
    assert [call[4] for call in published[3 * each :]] == [False] * (3 * each)


def test_a_failing_smoke_publishes_nothing() -> None:
    journal = Journal()
    with pytest.raises(RuntimeError):
        Service(FakeVerification(), FakeManifest(("alpha",)), registries(journal, failing="wheels")).execute(
            request(dry_run=False)
        )
    assert not [call for call in journal.calls if call[0] == "publish"]


def test_only_the_named_products_are_released() -> None:
    journal = Journal()
    Service(FakeVerification(), FakeManifest(), registries(journal)).execute(request(products=("beta",)))
    assert {call[2] for call in journal.calls} == {"beta"}


def test_nothing_shipped_is_refused() -> None:
    with pytest.raises(Refused, match="no product ships"):
        Service(FakeVerification(), FakeManifest(()), registries(Journal())).execute(request())


class EmptyBuild(Build):
    """A registry the product has no package for."""

    def build(self, product: Product, scope: str, into: Path) -> list[Artifact]:
        return []


def test_a_product_with_nothing_to_install_is_not_smoked() -> None:
    journal = Journal()
    nothing = registries(journal)
    nothing["launcher"] = Registry(EmptyBuild(), FakeSmoke("launcher", journal), FakePublish("launcher", journal))
    Service(FakeVerification(), FakeManifest(("alpha",)), nothing).execute(request())
    assert not [call for call in journal.calls if call[:2] == ("smoke", "launcher")]


def test_a_tag_cannot_publish_multiple_products():
    journal = Journal()
    with pytest.raises(Refused, match="one verified product"):
        Service(FakeVerification(), FakeManifest(), registries(journal)).execute(request(dry_run=False))
    assert journal.calls == []


def test_malformed_gate_evidence_stops_before_any_registry_call():
    class Malformed:
        def products(self, revision):
            raise ValueError("invalid verified product list")

    journal = Journal()
    with pytest.raises(Refused, match="invalid verification evidence"):
        Service(Malformed(), FakeManifest(("alpha",)), registries(journal)).execute(request(dry_run=False))
    assert journal.calls == []


def test_library_only_builds_and_publishes_cargo() -> None:
    class LibraryManifest(FakeManifest):
        def read(self, product: str) -> Product:
            return Product(product, f"idiomatic-sh-{product}-sdk", "0.1.0", "MIT", "", True, None, ())

    journal = Journal()
    job = Service(FakeVerification(), LibraryManifest(("alpha",)), registries(journal))
    assert job.execute(request(dry_run=False)) == 0
    assert journal.calls == [
        ("build", "source", "alpha", SHARED),
        ("publish", "source", "alpha", SHARED, True),
        ("publish", "source", "alpha", SHARED, False),
    ]


def test_standalone_instrumentation_crate_requires_full_product_verification() -> None:
    class StandaloneManifest(FakeManifest):
        def read(self, product: str) -> Product:
            return Product(product, "idiomatic-instrumentation", "0.1.1", "MIT", "", True, None, ())

    class PartialVerification:
        def products(self, revision, *, require_tip=False):
            return frozenset({"ryo", "tastemaker"})

    class FullVerification:
        def products(self, revision, *, require_tip=False):
            return frozenset({"ryo", "tastemaker", "asymptote"})

    req = Request(("instrumentation",), False, Path("/scratch"), "refs/tags/idiomatic-sh-instrumentation-v0.1.1")
    partial_journal = Journal()
    with pytest.raises(Refused, match="verified instrumentation"):
        Service(PartialVerification(), StandaloneManifest(("instrumentation",)), registries(partial_journal)).execute(
            req
        )
    assert partial_journal.calls == []

    full_journal = Journal()
    assert (
        Service(FullVerification(), StandaloneManifest(("instrumentation",)), registries(full_journal)).execute(req)
        == 0
    )
    assert full_journal.calls == [
        ("build", "source", "instrumentation", SHARED),
        ("publish", "source", "instrumentation", SHARED, True),
        ("publish", "source", "instrumentation", SHARED, False),
    ]
