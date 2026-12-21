from __future__ import annotations

from ci.core.changed_scope.outbound.manifest.interface import ManifestOutboundPort

DEFAULT_CRATES: dict[str, tuple[tuple[str, str], ...]] = {
    "ryo": (
        ("table", "idiomatic-sh-ryo-table"),
        ("engine", "idiomatic-sh-ryo-engine"),
        ("sdk", "idiomatic-sh-ryo-sdk"),
    ),
    "tastemaker": (
        ("core", "idiomatic-sh-tastemaker-core"),
        ("cli", "idiomatic-sh-tastemaker"),
    ),
    "asymptote": (
        ("core", "idiomatic-sh-asymptote-core"),
        ("cli", "idiomatic-sh-asymptote"),
    ),
}
DEFAULT_LOCK_CRATES: dict[str, frozenset[str]] = {
    "ryo": frozenset({"engine"}),
    "tastemaker": frozenset(),
    "asymptote": frozenset({"core"}),
}


class FakeManifest(ManifestOutboundPort):
    """Products whose `asymptote.toml` tool targets reference another product or per-crate tools."""

    def __init__(
        self,
        named: dict[str, set[str]] | None = None,
        declared: dict[str, tuple[tuple[str, str], ...]] | None = None,
        locks: dict[str, frozenset[str]] | None = None,
    ) -> None:
        self.table = {} if named is None else named
        self.declared = DEFAULT_CRATES if declared is None else declared
        self.locks = DEFAULT_LOCK_CRATES if locks is None else locks

    def named(self, product: str) -> frozenset[str]:
        return frozenset(self.table.get(product, set()))

    def crates(self, product: str) -> tuple[tuple[str, str], ...]:
        return self.declared.get(product, ())

    def lock_crates(self, product: str) -> frozenset[str]:
        return self.locks.get(product, frozenset())
