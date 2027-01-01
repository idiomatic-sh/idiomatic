from __future__ import annotations

from typing import Protocol

from ci.core.release.outbound.registry.interface import RegistryOutboundPort
from ci.core.release.outbound.registry.types import PublishedCrate


class Journal(Protocol):
    calls: list[tuple]


class FakeRegistry(RegistryOutboundPort):
    """Published package versions, yanked versions, and registered identities backed by in-memory sets."""

    def __init__(
        self,
        journal: Journal,
        published: dict[tuple[str, str], tuple[PublishedCrate, ...]] | None = None,
        versions: set[tuple[str, str]] | None = None,
        registered: set[str] | None = None,
        yanked: set[tuple[str, str]] | None = None,
    ) -> None:
        self.journal = journal
        self.published = {} if published is None else published
        self.versions = set() if versions is None else set(versions)
        self.registered = set() if registered is None else set(registered)
        self.yanked = set() if yanked is None else set(yanked)
        self.versions |= self.yanked
        for crates in self.published.values():
            for crate in crates:
                self.versions.add((crate.name, crate.version))
                self.registered.add(crate.name)

    def published_crates(self, product: str, revision: str, version: str) -> tuple[PublishedCrate, ...]:
        self.journal.calls.append(("published_crates", product, revision, version))
        return self.published.get((product, version), ())

    def version_published(self, package: str, version: str) -> bool:
        self.journal.calls.append(("version_published", package, version))
        core = version.split("+", 1)[0]
        return any(pkg == package and ver.split("+", 1)[0] == core for pkg, ver in self.versions)

    def version_available(self, package: str, version: str) -> bool:
        self.journal.calls.append(("version_available", package, version))
        return (package, version) in self.versions and (package, version) not in self.yanked

    def package_registered(self, package: str) -> bool:
        self.journal.calls.append(("package_registered", package))
        return package in self.registered
