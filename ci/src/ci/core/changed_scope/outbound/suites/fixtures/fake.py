from __future__ import annotations

from ci.core.changed_scope.outbound.suites.interface import SuitesOutboundPort


class FakeManifest(SuitesOutboundPort):
    """Each product's declared groups and SDK API presence; a product missing from `declared` has no manifest."""

    def __init__(self, declared: dict[str, set[str]], api_packages: dict[str, str] | None = None) -> None:
        self.declared = declared
        self.api_packages = api_packages or {}

    def groups(self, product: str) -> frozenset[str] | None:
        return frozenset(self.declared[product]) if product in self.declared else None

    def tools(self, product: str, group: str) -> tuple[str, ...]:
        if group not in self.declared.get(product, set()):
            return ()
        if group == "mutations":
            return ("mutations/core", "mutations/cli")
        return ("test-default", "smoke")

    def api_package(self, product: str) -> str | None:
        return self.api_packages.get(product)
